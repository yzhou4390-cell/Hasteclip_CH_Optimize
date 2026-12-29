//! A small GPU-heavy window used only for performance measurements.
//!
//! It renders a full-screen shader whose cost is controlled by LOAD, presenting
//! at the display's refresh rate. Run it beside HasteClip to see how much the
//! capture pipeline steals from a game-like workload. Windows only.
//!
//!   cargo run --release -p capture --example gpu_load
//!
//! Env: LOAD=n (pixel-shader iterations, default 300), SECS=n (default 20),
//! WIDTH/HEIGHT (default the desktop's 2560x1440), NOVSYNC=1 (present unthrottled).

#[cfg(windows)]
fn main() {
    use std::time::Instant;
    use windows::core::{Interface, Result, s, w};
    use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
    use windows::Win32::Graphics::Direct3D::{
        D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D_DRIVER_TYPE_HARDWARE, ID3DBlob,
    };
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIFactory1, IDXGIFactory2,
        DXGI_MWA_NO_ALT_ENTER, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
        DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
    };
    use windows::Win32::Foundation::{HMODULE, HWND};
    use windows::Win32::UI::WindowsAndMessaging::*;

    const SHADER: &str = r#"
        cbuffer Params : register(b0) {
            float4 params; // iterations, time, width, height
        };
        struct V { float4 pos : SV_Position; float2 uv : TEXCOORD0; };
        V vs_main(uint id : SV_VertexID) {
            float2 p = float2((id << 1) & 2, id & 2);
            V o;
            o.pos = float4(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
            o.uv = p;
            return o;
        }
        float4 ps_main(V i) : SV_Target {
            float2 base = i.uv * 2.0 - 1.0;
            float t = params.y;
            float a = sin(base.x * 5.0 + t * 1.7) + cos(base.y * 4.3 - t * 1.1);
            float b = sin((base.x + base.y) * 3.1 - t * 2.3);
            float c = cos(base.x * base.y * 6.0 + t * 0.9);
            return float4(0.5 + 0.5 * cos(t + float3(a, b, c) * 2.0 + float3(0.0, 2.1, 4.2)), 1.0);
        }
    "#;

    fn compile(source: &str, entry: windows::core::PCSTR, target: windows::core::PCSTR) -> Result<ID3DBlob> {
        unsafe {
            let mut code = None;
            let mut errors = None;
            let result = D3DCompile(
                source.as_ptr().cast(),
                source.len(),
                s!("gpu_load"),
                None,
                None,
                entry,
                target,
                0,
                0,
                &mut code,
                Some(&mut errors),
            );
            if let Err(e) = result {
                let message = errors
                    .map(|b: ID3DBlob| {
                        String::from_utf8_lossy(std::slice::from_raw_parts(
                            b.GetBufferPointer().cast::<u8>(),
                            b.GetBufferSize(),
                        ))
                        .into_owned()
                    })
                    .unwrap_or_default();
                panic!("shader compile failed: {e} {message}");
            }
            Ok(code.expect("shader compiler produced no code"))
        }
    }
    fn bytes(blob: &ID3DBlob) -> &[u8] {
        unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()) }
    }
    let env = |key: &str| std::env::var(key).ok();
    let load: f32 = env("LOAD").and_then(|v| v.parse().ok()).unwrap_or(300.0);
    let seconds: f32 = env("SECS").and_then(|v| v.parse().ok()).unwrap_or(20.0);
    let width: u32 = env("WIDTH").and_then(|v| v.parse().ok()).unwrap_or(2560);
    let height: u32 = env("HEIGHT").and_then(|v| v.parse().ok()).unwrap_or(1440);
    let vsync = env("NOVSYNC").is_none();
    let passes = load.max(1.0) as u32;
    let result = (|| -> Result<()> {
        unsafe {
            let hwnd: HWND = CreateWindowExW(
                WS_EX_APPWINDOW,
                w!("STATIC"),
                w!("HasteClip GPU load probe"),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                width as i32,
                height as i32,
                None,
                None,
                None,
                None,
            )?;
            // Use the discrete graphics card, as a game would, not whichever
            // adapter the desktop happens to hand out for a new D3D11 device.
            let enumerator: IDXGIFactory1 = CreateDXGIFactory1()?;
            let mut chosen: Option<IDXGIAdapter1> = None;
            let mut best = 0usize;
            for i in 0.. {
                let Ok(adapter) = enumerator.EnumAdapters1(i) else { break };
                let desc = adapter.GetDesc1()?;
                let vram = desc.DedicatedVideoMemory;
                let end = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
                println!(
                    "ADAPTER {i}: {} vram_mb={} vendor={:#x} device={:#x} flags={:#x} has_output={}",
                    String::from_utf16_lossy(&desc.Description[..end]),
                    vram / 1024 / 1024,
                    desc.VendorId,
                    desc.DeviceId,
                    desc.Flags,
                    adapter.EnumOutputs(0).is_ok()
                );
                if vram > best {
                    best = vram;
                    chosen = Some(adapter);
                }
            }
            let adapter: IDXGIAdapter = chosen.expect("no graphics adapter").cast()?;
            let factory: IDXGIFactory2 = adapter.GetParent()?;
            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                Some(&adapter),
                windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device: ID3D11Device = device.unwrap();
            let context: ID3D11DeviceContext = context.unwrap();
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: width,
                Height: height,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                Flags: 0,
                Stereo: false.into(),
            };
            let swap = factory.CreateSwapChainForHwnd(&device, hwnd, &desc, None, None)?;
            let _ = factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);
            let backbuffer: ID3D11Texture2D = swap.GetBuffer(0)?;
            let mut rtv = None;
            device.CreateRenderTargetView(&backbuffer, None, Some(&mut rtv))?;
            let rtv: ID3D11RenderTargetView = rtv.unwrap();
            let vs_code = compile(SHADER, s!("vs_main"), s!("vs_4_0"))?;
            let ps_code = compile(SHADER, s!("ps_main"), s!("ps_4_0"))?;
            let mut vs = None;
            let mut ps = None;
            device.CreateVertexShader(bytes(&vs_code), None, Some(&mut vs))?;
            device.CreatePixelShader(bytes(&ps_code), None, Some(&mut ps))?;
            let vs: ID3D11VertexShader = vs.unwrap();
            let ps: ID3D11PixelShader = ps.unwrap();
            let cb_desc = D3D11_BUFFER_DESC {
                ByteWidth: 16,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            };
            let mut cb = None;
            device.CreateBuffer(&cb_desc, None, Some(&mut cb))?;
            let cb: ID3D11Buffer = cb.unwrap();
            let viewport = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: width as f32,
                Height: height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };
            context.RSSetViewports(Some(&[viewport]));
            let rs_desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            };
            let mut rs = None;
            device.CreateRasterizerState(&rs_desc, Some(&mut rs))?;
            context.RSSetState(rs.as_ref());
            context.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&vs, None);
            context.PSSetShader(&ps, None);
            context.PSSetConstantBuffers(0, Some(&[Some(cb.clone())]));
            let _ = SetForegroundWindow(hwnd);
            println!("START load={load} width={width} height={height} vsync={vsync} secs={seconds}");
            use std::io::Write;
            let _ = std::io::stdout().flush();
            let start = Instant::now();
            let mut last_report = Instant::now();
            let mut frames = 0u64;
            let mut total_frames = 0u64;
            loop {
                let t = start.elapsed().as_secs_f32();
                let data: [f32; 4] = [load, t, width as f32, height as f32];
                context.UpdateSubresource(&cb, 0, None, data.as_ptr().cast(), 0, 0);
                context.ClearRenderTargetView(&rtv, &[0.0, 0.0, 0.0, 1.0]);
                // Each pass shades every pixel again: a deterministic way to
                // make a game-sized graphics load without a long shader loop.
                for _ in 0..passes {
                    context.Draw(3, 0);
                }
                swap.Present(if vsync { 1 } else { 0 }, DXGI_PRESENT(0)).ok()?;
                frames += 1;
                total_frames += 1;
                if total_frames == 2 {
                    let mut tex_desc = D3D11_TEXTURE2D_DESC::default();
                    backbuffer.GetDesc(&mut tex_desc);
                    tex_desc.Usage = D3D11_USAGE_STAGING;
                    tex_desc.BindFlags = 0;
                    tex_desc.MiscFlags = 0;
                    tex_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                    let mut staging = None;
                    device.CreateTexture2D(&tex_desc, None, Some(&mut staging))?;
                    let staging: ID3D11Texture2D = staging.unwrap();
                    context.CopyResource(&staging, &backbuffer);
                    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                    context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
                    print!("READBACK");
                    for (x, y) in [
                        (10usize, 10usize),
                        (width as usize / 4, height as usize / 4),
                        (width as usize / 2, height as usize / 2),
                        (width as usize * 3 / 4, height as usize * 3 / 4),
                        (width as usize - 10, height as usize - 10),
                    ] {
                        let at = y * mapped.RowPitch as usize + x * 4;
                        let px = std::slice::from_raw_parts((mapped.pData as *const u8).add(at), 4);
                        print!(" {px:?}");
                    }
                    println!(" backbuffer={}x{}", tex_desc.Width, tex_desc.Height);
                    context.Unmap(&staging, 0);
                }
                let now = Instant::now();
                if now.duration_since(last_report).as_secs_f32() >= 1.0 {
                    println!(
                        "t={:.1}s fps={:.1} avg_fps={:.1}",
                        now.duration_since(start).as_secs_f32(),
                        frames as f64 / now.duration_since(last_report).as_secs_f64(),
                        total_frames as f64 / now.duration_since(start).as_secs_f64()
                    );
                    let _ = std::io::stdout().flush();
                    last_report = now;
                    frames = 0;
                }
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                if t >= seconds {
                    break;
                }
            }
            println!("DONE frames={total_frames} elapsed={:.2}s", start.elapsed().as_secs_f64());
            let _ = std::io::stdout().flush();
            let _ = DestroyWindow(hwnd);
        }
        Ok(())
    })();
    if let Err(e) = result {
        eprintln!("gpu_load failed: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("gpu_load only runs on Windows");
}
