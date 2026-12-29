//! Rolling storage limit for the local clip library.
//!
//! When enabled, the total of local video clips and the originals/edits kept
//! beside them must stay under the chosen limit. If saving a clip takes the
//! library over it, the oldest clips go first, permanently, until the total is
//! back under the limit. The newest video is always kept (the library is a
//! rolling window, not an empty folder), and clips in use are left for the
//! next pass. Screenshots and cloud-only cards take no room here and are not
//! touched.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::clips::{self, Clip};
use crate::{App, store};

/// The limit chosen when the feature is first turned on, in whole GB.
pub(crate) const DEFAULT_LIMIT_GB: u32 = 50;
pub(crate) const MAX_LIMIT_GB: u32 = 100_000;

/// Bytes one local video contributes to the library's size. Edits keep their
/// original and sidecar files beside the library, which this includes so the
/// limit reflects the room freeing a clip actually returns.
pub(crate) fn clip_bytes(clip: &Clip) -> u64 {
    clip.size_bytes.saturating_add(clip.kept_bytes)
}

/// Whether a card uses the local library's room and takes part in the rolling
/// limit. A card only in the cloud shows its remote sizes but has no local
/// file; a screenshot is not a clip for this limit.
pub(crate) fn counts(clip: &Clip) -> bool {
    !clip.cloud_only() && !clip.is_image()
}

/// What the limit counts now, in bytes.
pub(crate) fn used_bytes(clips: &[Clip]) -> u64 {
    clips.iter().filter(|c| counts(c)).fold(0u64, |total, c| total.saturating_add(clip_bytes(c)))
}

/// A whole number of GB as bytes, saturating instead of wrapping.
pub(crate) fn limit_bytes(gb: u32) -> u64 {
    u64::from(gb).saturating_mul(1024 * 1024 * 1024)
}

/// What one cleanup pass would do now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    /// What the limit counts before any removal.
    pub used: u64,
    /// What it would count after the planned removals.
    pub remaining: u64,
    /// The clips to remove, oldest first.
    pub remove: Vec<PathBuf>,
    /// Old clips skipped because they're in use, plus the newest clip if it was
    /// reached before getting under the limit.
    pub blocked: usize,
}

/// Plan a pass, oldest first among local videos. `protected` holds clips in
/// use (playing, editing, rendering, uploading or being saved); the newest
/// video is always kept as well. The plan can leave the library over the limit
/// when every remaining clip must be kept; the caller retries after they're
/// released.
pub(crate) fn plan(clips: &[Clip], limit: u64, protected: &HashSet<PathBuf>) -> Plan {
    let mut candidates: Vec<&Clip> = clips.iter().filter(|c| counts(c)).collect();
    candidates.sort_by(|a, b| a.captured_at().cmp(&b.captured_at()).then_with(|| a.path.cmp(&b.path)));
    let used = used_bytes(clips);
    if used <= limit {
        return Plan { used, remaining: used, remove: Vec::new(), blocked: 0 };
    }
    let newest = candidates.last().map(|c| c.path.clone());
    let mut remaining = used;
    let mut remove = Vec::new();
    let mut blocked = 0;
    for clip in candidates {
        if remaining <= limit {
            break;
        }
        if protected.contains(&clip.path) || newest.as_ref() == Some(&clip.path) {
            blocked += 1;
            continue;
        }
        remaining = remaining.saturating_sub(clip_bytes(clip));
        remove.push(clip.path.clone());
    }
    Plan { used, remaining, remove, blocked }
}

struct CapacityDelete {
    deleted: usize,
    freed: u64,
    error: Option<String>,
}

impl App {
    /// Run one pass of the storage limit. Called about once a second from the
    /// app's background logic, so it also runs from the tray and after each
    /// freshly saved clip, and retries clips that were busy.
    pub(crate) fn enforce_library_limit(&mut self) {
        let Some(gb) = self.settings.library_limit_gb else {
            self.retention_problem = None;
            return;
        };
        let limit = limit_bytes(gb);
        let used = used_bytes(&self.clips);
        if used <= limit {
            self.retention_problem = None;
            return;
        }
        let protected = self.retention_protected();
        let plan = plan(&self.clips, limit, &protected);
        if plan.remove.is_empty() {
            let why = if plan.blocked > 0 {
                format!("还有 {} 个片段正在使用，或是必须保留的最新片段", plan.blocked)
            } else {
                "当前没有可自动清理的旧片段".to_owned()
            };
            self.set_retention_problem(format!(
                "自动清理暂时停下：仍超出上限 {}，{why}；稍后会自动重试。",
                clips::human_bytes(plan.remaining.saturating_sub(limit))
            ));
            return;
        }
        let outcome = self.delete_for_capacity(&plan.remove);
        if let Some(error) = outcome.error {
            self.set_retention_problem(error);
        } else {
            self.retention_problem = None;
        }
        if outcome.deleted > 0 && self.retention_problem.is_none() {
            self.toast_icon(
                crate::theme::icon::TRASH,
                format!("容量上限：已永久清理 {} 个最旧片段，释放 {}。", outcome.deleted, clips::human_bytes(outcome.freed)),
            );
        }
    }

    /// The current cleanup problem, said once when it changes (the Settings
    /// row keeps showing it while it lasts).
    fn set_retention_problem(&mut self, problem: String) {
        if self.retention_problem.as_deref() != Some(problem.as_str()) {
            self.toast_error(problem.clone());
            self.retention_problem = Some(problem);
        }
    }

    /// Clips a cleanup pass must leave alone: the player's and editor's open
    /// clip, clips being rendered, shared, uploaded or downloaded, and a clip
    /// whose local copy is being removed after its cloud copy was verified.
    fn retention_protected(&self) -> HashSet<PathBuf> {
        let mut paths = HashSet::new();
        if let Some(viewer) = &self.viewer {
            paths.insert(viewer.clip().to_path_buf());
        }
        if let Some(editor) = &self.editor {
            paths.insert(editor.clip().to_path_buf());
        }
        for job in &self.renders {
            paths.insert(job.source.clone());
            paths.insert(job.dest.clone());
        }
        for job in &self.link_jobs {
            paths.insert(job.clip_path().to_path_buf());
        }
        paths.extend(self.cloud.active_file_paths());
        paths
    }

    /// Permanently remove the planned clips from this computer. A clip whose
    /// current version is in the cloud keeps its card and cloud copy (it turns
    /// into a cloud-only card); a clip only here is removed from the library,
    /// collections, markers and links as a permanent deletion would. No Bin
    /// and no Undo: those wouldn't release the space the limit is enforcing.
    fn delete_for_capacity(&mut self, paths: &[PathBuf]) -> CapacityDelete {
        let mut library = self.clips.clone();
        let mut removed = Vec::new();
        let mut kept_in_cloud = Vec::new();
        let mut freed = 0u64;
        let mut error = None;
        for path in paths {
            let Some(i) = library.iter().position(|c| &c.path == path) else { continue };
            if !counts(&library[i]) {
                continue;
            }
            let keep_cloud = self.in_cloud(path);
            let clip = library.remove(i);
            media::pcm::release(path);
            crate::proxy::release(path);
            match store::delete(&clip, &library, true) {
                Ok(_) => {
                    freed = freed.saturating_add(clip_bytes(&clip));
                    if keep_cloud {
                        kept_in_cloud.push(path.clone());
                    } else {
                        removed.push(path.clone());
                    }
                }
                Err(e) => {
                    error = Some(format!("无法清理最旧片段“{}”：{e}。其余片段会在下一轮继续处理。", clip.title()));
                    library.insert(i, clip);
                }
            }
        }
        if removed.is_empty() && kept_in_cloud.is_empty() {
            return CapacityDelete { deleted: 0, freed, error };
        }
        // Their files are gone; the cards stay and play from the cloud.
        for path in &kept_in_cloud {
            let place = crate::cloud_ui::place_in_library(&self.settings.output_dir, path);
            self.cloud.index.moved_to_cloud(path, place);
        }
        if !removed.is_empty() {
            self.collections.forget(&removed);
            crate::moments::forget(&removed);
            for path in &removed {
                self.links.deleted(path);
                // A stale cloud version, if the clip was edited after its last
                // backup: it goes with the local clip, no Undo entry needed.
                self.cloud.index.deleted(path);
            }
        }
        self.refresh_clips();
        CapacityDelete { deleted: removed.len() + kept_in_cloud.len(), freed, error }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;

    fn clip(day: u32, mb: u64, kept_mb: u64) -> Clip {
        let name = format!("recording_2026-01-{day:02}_10-00-00.mp4");
        Clip {
            path: PathBuf::from(&name),
            name,
            modified: std::time::SystemTime::UNIX_EPOCH,
            created: None,
            size_bytes: mb * MB,
            id: None,
            original: None,
            folder: None,
            kept_bytes: kept_mb * MB,
            cloud: None,
        }
    }

    fn image(day: u32, mb: u64) -> Clip {
        let mut c = clip(day, mb, 0);
        c.name = format!("screenshot_2026-01-{day:02}_10-00-00.png");
        c.path = PathBuf::from(&c.name);
        c
    }

    #[test]
    fn only_local_videos_and_their_kept_assets_count() {
        let clips = vec![clip(1, 100, 30), clip(2, 40, 0), image(3, 500)];
        let mut cloud = clip(4, 900, 100);
        cloud.cloud = Some("cloud-id".into());
        let mut clips = clips;
        clips.push(cloud);
        assert_eq!(used_bytes(&clips), 170 * MB);
    }

    #[test]
    fn oldest_clips_go_first_until_under_the_limit() {
        let (old, middle, newest) = (clip(1, 40, 0), clip(2, 40, 5), clip(3, 40, 0));
        let clips = vec![newest.clone(), old.clone(), middle.clone()];
        let none = HashSet::new();
        let first = plan(&clips, 100 * MB, &none);
        assert_eq!(first.used, 125 * MB);
        assert_eq!(first.remove, vec![old.path.clone()]);
        assert_eq!(first.remaining, 85 * MB);
        assert_eq!(first.blocked, 0);
        let second = plan(&clips, 84 * MB, &none);
        assert_eq!(second.remove, vec![old.path.clone(), middle.path.clone()]);
        assert_eq!(second.remaining, 40 * MB);
        // Already inside the limit: nothing to do.
        assert!(plan(&clips, 125 * MB, &none).remove.is_empty());
    }

    #[test]
    fn newest_and_in_use_clips_are_left_alone() {
        let (old, middle, newest) = (clip(1, 40, 0), clip(2, 40, 0), clip(3, 40, 0));
        let clips = vec![old.clone(), middle.clone(), newest.clone()];
        let protected = HashSet::from([old.path.clone()]);
        let p = plan(&clips, 50 * MB, &protected);
        // The oldest is busy; the middle goes; the newest is the rolling window's anchor.
        assert_eq!(p.remove, vec![middle.path.clone()]);
        assert_eq!(p.remaining, 80 * MB);
        assert_eq!(p.blocked, 2);
        // A single new clip larger than the limit is kept and reported, not deleted immediately.
        let only = vec![clip(9, 200, 0)];
        let p = plan(&only, 100 * MB, &HashSet::new());
        assert!(p.remove.is_empty());
        assert_eq!(p.remaining, 200 * MB);
        assert_eq!(p.blocked, 1);
    }

    #[test]
    fn screenshots_and_cloud_only_cards_never_trigger_or_join_cleanup() {
        let mut cloud = clip(1, 500, 0);
        cloud.cloud = Some("id".into());
        let clips = vec![image(2, 1000), cloud];
        let p = plan(&clips, 1 * MB, &HashSet::new());
        assert!(p.remove.is_empty());
        assert_eq!(p.remaining, 0);
        assert_eq!(p.blocked, 0);
    }

    #[test]
    fn gibibytes_convert_without_overflow() {
        assert_eq!(limit_bytes(1), 1024 * MB);
        assert_eq!(limit_bytes(MAX_LIMIT_GB), u64::from(MAX_LIMIT_GB) * 1024 * MB);
    }
}
