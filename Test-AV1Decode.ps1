#requires -Version 5.1
<#
.SYNOPSIS
    Reports whether each DXGI graphics adapter exposes the AV1 Main decoder profile.

.DESCRIPTION
    Uses Direct3D 11's ID3D11VideoDevice to ask each adapter's driver for its
    DXVA decoder profiles, then checks for D3D11_DECODER_PROFILE_AV1_VLD_PROFILE0
    (b8be4ccb-cf53-46ba-8d59-d6b8a6da5d2a).

    This checks driver-reported decoder capability. It does not prove that the
    AV1 Video Extension or a particular player is installed and configured.

.EXAMPLE
    powershell.exe -ExecutionPolicy Bypass -File .\Test-AV1Decode.ps1

.EXAMPLE
    .\Test-AV1Decode.ps1 -ShowProfiles
#>
[CmdletBinding()]
param(
    [switch]$ShowProfiles
)

$nativeSource = @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public sealed class Av1AdapterResult
{
    public string Name;
    public uint VendorId;
    public uint DeviceId;
    public long Luid;
    public ulong DedicatedVideoMemoryBytes;
    public bool IsSoftware;
    public bool SupportsAv1;
    public string[] Profiles;
    public string Error;
}

public static class Av1DecodeProbe
{
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct DXGI_ADAPTER_DESC1
    {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)]
        public string Description;
        public uint VendorId;
        public uint DeviceId;
        public uint SubSysId;
        public uint Revision;
        public UIntPtr DedicatedVideoMemory;
        public UIntPtr DedicatedSystemMemory;
        public UIntPtr SharedSystemMemory;
        public long AdapterLuid;
        public uint Flags;
    }

    [DllImport("dxgi.dll")]
    private static extern int CreateDXGIFactory1(IntPtr riid, out IntPtr ppFactory);

    [DllImport("d3d11.dll")]
    private static extern int D3D11CreateDevice(
        IntPtr pAdapter, int DriverType, IntPtr Software, uint Flags,
        IntPtr pFeatureLevels, uint FeatureLevels, uint SDKVersion,
        out IntPtr ppDevice, out uint pFeatureLevel, out IntPtr ppImmediateContext);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int EnumAdapters1Delegate(IntPtr self, uint index, out IntPtr ppAdapter);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int GetDesc1Delegate(IntPtr self, IntPtr pDesc);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int QueryInterfaceDelegate(IntPtr self, IntPtr riid, out IntPtr ppv);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint GetCountDelegate(IntPtr self);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int GetProfileDelegate(IntPtr self, uint index, out Guid profile);

    private const string Av1MainProfile = "b8be4ccb-cf53-46ba-8d59-d6b8a6da5d2a";

    public static Av1AdapterResult[] CheckAll()
    {
        List<Av1AdapterResult> results = new List<Av1AdapterResult>();
        IntPtr factory = IntPtr.Zero;
        IntPtr iidPtr = IntPtr.Zero;
        IntPtr descPtr = IntPtr.Zero;

        try
        {
            Guid factoryIid = new Guid("770aae78-f26f-4dba-a829-253c83d1b387");
            iidPtr = Marshal.AllocHGlobal(16);
            Marshal.StructureToPtr(factoryIid, iidPtr, false);

            int hr = CreateDXGIFactory1(iidPtr, out factory);
            if (hr != 0)
                throw new Exception(String.Format("CreateDXGIFactory1 failed: 0x{0:X8}", hr));

            IntPtr factoryVtable = Marshal.ReadIntPtr(factory);
            EnumAdapters1Delegate enumAdapters = (EnumAdapters1Delegate)Marshal.GetDelegateForFunctionPointer(
                Marshal.ReadIntPtr(factoryVtable, 12 * IntPtr.Size), typeof(EnumAdapters1Delegate));

            int descSize = Marshal.SizeOf(typeof(DXGI_ADAPTER_DESC1));
            descPtr = Marshal.AllocHGlobal(descSize);

            for (uint index = 0; ; index++)
            {
                IntPtr adapter = IntPtr.Zero;
                hr = enumAdapters(factory, index, out adapter);
                if (hr != 0)
                    break;

                try
                {
                    DXGI_ADAPTER_DESC1 desc = new DXGI_ADAPTER_DESC1();
                    IntPtr adapterVtable = Marshal.ReadIntPtr(adapter);
                    GetDesc1Delegate getDesc = (GetDesc1Delegate)Marshal.GetDelegateForFunctionPointer(
                        Marshal.ReadIntPtr(adapterVtable, 10 * IntPtr.Size), typeof(GetDesc1Delegate));

                    hr = getDesc(adapter, descPtr);
                    if (hr == 0)
                        desc = (DXGI_ADAPTER_DESC1)Marshal.PtrToStructure(descPtr, typeof(DXGI_ADAPTER_DESC1));

                    Av1AdapterResult result = new Av1AdapterResult();
                    result.Name = desc.Description;
                    result.VendorId = desc.VendorId;
                    result.DeviceId = desc.DeviceId;
                    result.Luid = desc.AdapterLuid;
                    result.DedicatedVideoMemoryBytes = desc.DedicatedVideoMemory.ToUInt64();
                    result.IsSoftware = (desc.Flags & 2) != 0;

                    string error;
                    result.Profiles = GetProfiles(adapter, out error);
                    result.Error = error;
                    result.SupportsAv1 = Array.IndexOf(result.Profiles, Av1MainProfile) >= 0;
                    results.Add(result);
                }
                finally
                {
                    if (adapter != IntPtr.Zero)
                        Marshal.Release(adapter);
                }
            }
        }
        finally
        {
            if (descPtr != IntPtr.Zero) Marshal.FreeHGlobal(descPtr);
            if (iidPtr != IntPtr.Zero) Marshal.FreeHGlobal(iidPtr);
            if (factory != IntPtr.Zero) Marshal.Release(factory);
        }

        return results.ToArray();
    }

    private static string[] GetProfiles(IntPtr adapter, out string error)
    {
        error = null;
        IntPtr device = IntPtr.Zero;
        IntPtr context = IntPtr.Zero;
        IntPtr video = IntPtr.Zero;
        IntPtr iidPtr = IntPtr.Zero;
        List<string> result = new List<string>();

        try
        {
            uint featureLevel;
            int hr = D3D11CreateDevice(adapter, 0, IntPtr.Zero, 0, IntPtr.Zero, 0, 7,
                out device, out featureLevel, out context);
            if (hr != 0)
            {
                error = String.Format("D3D11CreateDevice failed: 0x{0:X8}", hr);
                return result.ToArray();
            }

            Guid videoIid = new Guid("10ec4d5b-975a-4689-b9e4-d0aac30fe333");
            iidPtr = Marshal.AllocHGlobal(16);
            Marshal.StructureToPtr(videoIid, iidPtr, false);

            IntPtr deviceVtable = Marshal.ReadIntPtr(device);
            QueryInterfaceDelegate queryInterface = (QueryInterfaceDelegate)Marshal.GetDelegateForFunctionPointer(
                Marshal.ReadIntPtr(deviceVtable, 0), typeof(QueryInterfaceDelegate));
            hr = queryInterface(device, iidPtr, out video);
            if (hr != 0)
            {
                error = String.Format("QueryInterface failed: 0x{0:X8}", hr);
                return result.ToArray();
            }

            IntPtr videoVtable = Marshal.ReadIntPtr(video);
            GetCountDelegate getCount = (GetCountDelegate)Marshal.GetDelegateForFunctionPointer(
                Marshal.ReadIntPtr(videoVtable, 11 * IntPtr.Size), typeof(GetCountDelegate));
            GetProfileDelegate getProfile = (GetProfileDelegate)Marshal.GetDelegateForFunctionPointer(
                Marshal.ReadIntPtr(videoVtable, 12 * IntPtr.Size), typeof(GetProfileDelegate));

            uint count = getCount(video);
            for (uint i = 0; i < count; i++)
            {
                Guid profile;
                hr = getProfile(video, i, out profile);
                if (hr == 0)
                    result.Add(profile.ToString("D"));
            }
        }
        finally
        {
            if (video != IntPtr.Zero) Marshal.Release(video);
            if (iidPtr != IntPtr.Zero) Marshal.FreeHGlobal(iidPtr);
            if (context != IntPtr.Zero) Marshal.Release(context);
            if (device != IntPtr.Zero) Marshal.Release(device);
        }

        return result.ToArray();
    }
}
'@

Add-Type -TypeDefinition $nativeSource -Language CSharp

$rawResults = [Av1DecodeProbe]::CheckAll()
if (-not $rawResults -or $rawResults.Count -eq 0) {
    Write-Error 'No DXGI adapters could be enumerated.'
    exit 1
}

# Some display-driver setups expose the same GPU model more than once.
$seen = @{}
$results = foreach ($item in $rawResults) {
    $key = '{0}:{1}' -f $item.VendorId, $item.DeviceId
    if (-not $seen.ContainsKey($key)) {
        $seen[$key] = $true
        $item
    }
}

$rows = foreach ($item in $results) {
    $vendor = switch ($item.VendorId) {
        0x10DE { 'NVIDIA' }
        0x1002 { 'AMD' }
        0x8086 { 'Intel' }
        0x1414 { 'Microsoft' }
        default { '0x{0:X4}' -f $item.VendorId }
    }

    if ($item.IsSoftware) {
        $status = 'Software adapter'
        $av1 = $null
    } elseif ($item.Error) {
        $status = 'Query failed: ' + $item.Error
        $av1 = $null
    } elseif ($item.SupportsAv1) {
        $status = 'OK'
        $av1 = $true
    } else {
        $status = 'No AV1 Main decoder profile'
        $av1 = $false
    }

    [pscustomobject]@{
        Adapter               = $item.Name
        Vendor                = $vendor
        DeviceId              = ('0x{0:X4}' -f $item.DeviceId)
        AV1HardwareDecode     = $av1
        Status                = $status
        DedicatedVRAM_MiB     = [math]::Round($item.DedicatedVideoMemoryBytes / 1MB, 0)
        DecoderProfileCount   = $item.Profiles.Count
    }
}

$rows | Format-Table -AutoSize

if ($ShowProfiles) {
    foreach ($item in $results) {
        Write-Output ('--- {0} (LUID {1}) ---' -f $item.Name, $item.Luid)
        $item.Profiles
    }
}

if ($rows | Where-Object { $_.AV1HardwareDecode -eq $true }) {
    Write-Output 'RESULT: At least one hardware adapter reports the AV1 Main decoder profile.'
    exit 0
}

Write-Output 'RESULT: No hardware adapter reports the AV1 Main decoder profile. AV1 decoding will be software-only.'
exit 2
