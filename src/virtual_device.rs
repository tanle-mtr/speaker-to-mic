//! Manage SpeakerToMic's own self-developed kernel microphone driver.
//! No third-party driver (such as VB-Cable) is downloaded or installed anywhere.
//!
//! The kernel driver `.sys` is compiled in GitHub Actions from the Rust sources in `driver/`
//! and signed with this project's test code-signing certificate. Public certificate is bundled
//! inside the package so Windows trusts the driver once imported (and test signing is enabled).

use crate::audio::devices;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// The signed driver package is embedded directly into the executable: installation
/// works completely offline and never depends on GitHub connectivity or TLS setup.
const EMBEDDED_DRIVER_ZIP: &[u8] = include_bytes!("../assets/stmic_driver.zip");

const DRIVER_INF_NAME: &str = "stmic_driver.inf";
const DRIVER_CER_NAME: &str = "SpeakerToMicDriver.cer";

/// Our own microphone capture endpoints visible to Windows.
pub fn list_own_microphones() -> Vec<String> {
    devices::list_capture_devices()
        .into_iter()
        .filter(|n| n.to_lowercase().contains("speakertomic"))
        .collect()
}

pub fn is_own_driver_active() -> bool {
    !list_own_microphones().is_empty()
}

#[repr(C)]
struct CodeIntegrityInfo {
    length: u32,
    options: u32,
}

unsafe extern "system" {
    fn NtQuerySystemInformation(
        info_class: u32,
        info: *mut core::ffi::c_void,
        length: u32,
        return_length: *mut u32,
    ) -> i32;
}

/// True when Windows kernel test signing is enabled (SystemCodeIntegrityInformation = 103,
/// CODE_INTEGRITY_OPTION_TEST_SIGN = 0x02). Requires no admin rights.
pub fn testsigning_enabled() -> bool {
    let mut info = CodeIntegrityInfo {
        length: std::mem::size_of::<CodeIntegrityInfo>() as u32,
        options: 0,
    };
    let status = unsafe {
        NtQuerySystemInformation(
            103,
            &mut info as *mut CodeIntegrityInfo as *mut core::ffi::c_void,
            info.length,
            std::ptr::null_mut(),
        )
    };
    status >= 0 && (info.options & 0x02) != 0
}

/// Extract the built-in (or user-supplied local) SpeakerToMic driver package, then run an
/// elevated script that imports our test certificate into Root/TrustedPublisher and
/// installs with pnputil. No network access is required.
pub fn install_self_driver(local_zip: Option<&Path>) -> Result<String> {
    let dir = prepare_package(local_zip)?;
    let inf = dir.join(DRIVER_INF_NAME);
    let cer = dir.join(DRIVER_CER_NAME);
    if !inf.exists() || !cer.exists() {
        bail!("驱动包不完整（缺少 {} 或 {}）", DRIVER_INF_NAME, DRIVER_CER_NAME);
    }
    run_installer_script(&inf, &cer)
}

fn prepare_package(local_zip: Option<&Path>) -> Result<PathBuf> {
    let temp = std::env::temp_dir().join("stmic_self_driver_pkg");
    if temp.exists() {
        let _ = std::fs::remove_dir_all(&temp);
    }
    std::fs::create_dir_all(&temp)?;

    let zip_path = match local_zip {
        Some(p) => p.to_path_buf(),
        None => {
            let target = temp.join("driver.zip");
            std::fs::write(&target, EMBEDDED_DRIVER_ZIP).context("释放内置自研驱动包失败")?;
            target
        }
    };

    let file = std::fs::File::open(&zip_path).context("打开自研驱动压缩包失败")?;
    let mut archive = zip::ZipArchive::new(file).context("解压自研驱动包失败")?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let clean = Path::new(entry.name())
            .file_name()
            .map(|s| s.to_os_string())
            .unwrap_or_default();
        if clean.is_empty() {
            continue;
        }
        let out_path = temp.join(clean);
        if let Ok(mut out) = std::fs::File::create(&out_path) {
            std::io::copy(&mut entry, &mut out)?;
        }
    }
    Ok(temp)
}

fn run_installer_script(inf: &Path, cer: &Path) -> Result<String> {
    let work = std::env::temp_dir().join("stmic_self_driver_install");
    std::fs::create_dir_all(&work)?;
    let result_file = work.join("result.txt");
    let log_file = work.join("install.log");
    let script_file = work.join("install.ps1");
    let _ = std::fs::remove_file(&result_file);

    let inf_s = inf.to_string_lossy().replace('\'', "''");
    let cer_s = cer.to_string_lossy().replace('\'', "''");
    let res_s = result_file.to_string_lossy().replace('\'', "''");
    let log_s = log_file.to_string_lossy().replace('\'', "''");

    // Pure ASCII PowerShell so Windows PowerShell 5.1 parses it cleanly without BOM issues.
    // A ROOT-enumerated virtual device needs an explicit devnode (what `devcon install` does);
    // `pnputil /add-driver` alone only adds the package to the driver store and never creates
    // the SpeakerToMic microphone. SetupAPI + newdev.dll achieve the same without devcon.exe.
    const TEMPLATE: &str = r#"$ErrorActionPreference = 'Continue'
$res = '__RES__'
$log = '__LOG__'
$inf = '__INF__'
$cer = '__CER__'
$src = @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;
public static class StMicSetup {
    [StructLayout(LayoutKind.Sequential)]
    public struct SP_DEVINFO_DATA { public uint cbSize; public Guid ClassGuid; public uint DevInst; public IntPtr Reserved; }
    [DllImport("setupapi.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern IntPtr SetupDiCreateDeviceInfoList(ref Guid ClassGuid, IntPtr hwndParent);
    [DllImport("setupapi.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern bool SetupDiCreateDeviceInfo(IntPtr set, string name, ref Guid cls, string desc, IntPtr parent, uint flags, out SP_DEVINFO_DATA data);
    [DllImport("setupapi.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern bool SetupDiSetDeviceRegistryProperty(IntPtr set, ref SP_DEVINFO_DATA data, uint prop, byte[] buf, uint size);
    [DllImport("setupapi.dll", SetLastError=true)]
    static extern bool SetupDiCallClassInstaller(uint func, IntPtr set, ref SP_DEVINFO_DATA data);
    [DllImport("setupapi.dll", SetLastError=true)]
    static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);
    [DllImport("newdev.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern bool UpdateDriverForPlugAndPlayDevices(IntPtr parent, string hwid, string inf, uint flags, out bool reboot);
    public static string CreateDevnode() {
        Guid media = new Guid("4d36e96c-e325-11ce-bfc1-08002be10318");
        // DICD_GENERATE_ID requires the root-enumerated device ID WITHOUT the "ROOT\"
        // prefix and without an instance suffix; SPDRP_HARDWAREID takes the full ID.
        string rootId = "SpeakerToMic";
        string hwid = @"ROOT\SpeakerToMic";
        IntPtr set = SetupDiCreateDeviceInfoList(ref media, IntPtr.Zero);
        if (set == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error(), "SetupDiCreateDeviceInfoList");
        try {
            SP_DEVINFO_DATA data = new SP_DEVINFO_DATA();
            data.cbSize = (uint)Marshal.SizeOf(typeof(SP_DEVINFO_DATA));
            if (!SetupDiCreateDeviceInfo(set, rootId, ref media, null, IntPtr.Zero, 0x1, out data))
                throw new Win32Exception(Marshal.GetLastWin32Error(), "SetupDiCreateDeviceInfo");
            byte[] id = Encoding.Unicode.GetBytes(hwid + "\0\0");
            if (!SetupDiSetDeviceRegistryProperty(set, ref data, 0x1, id, (uint)id.Length))
                throw new Win32Exception(Marshal.GetLastWin32Error(), "SetupDiSetDeviceRegistryProperty");
            // DIF_REGISTERDEVICE = 0x19 (0x12 is DIF_PROPERTYCHANGE, which needs different params).
            if (!SetupDiCallClassInstaller(0x19, set, ref data))
                throw new Win32Exception(Marshal.GetLastWin32Error(), "SetupDiCallClassInstaller");
        } finally { SetupDiDestroyDeviceInfoList(set); }
        return "ROOT devnode created";
    }
    public static string UpdateDriver(string infPath) {
        bool reboot;
        if (!UpdateDriverForPlugAndPlayDevices(IntPtr.Zero, @"ROOT\SpeakerToMic", infPath, 0x1, out reboot))
            throw new Win32Exception(Marshal.GetLastWin32Error(), "UpdateDriverForPlugAndPlayDevices");
        return "driver bound" + (reboot ? " (reboot pending)" : "");
    }
}
'@
$output = @()
try {
  Add-Type -TypeDefinition $src -Language CSharp
  Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\Root | Out-Null
  Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\TrustedPublisher | Out-Null
  $output += "cert: imported"
  $existing = @(Get-PnpDevice | Where-Object { $_.InstanceId -like 'ROOT\SPEAKERTOMIC*' })
  if ($existing.Count -eq 0) { $output += [StMicSetup]::CreateDevnode() }
  $output += [StMicSetup]::UpdateDriver($inf)
  $devs = @(Get-PnpDevice | Where-Object { $_.InstanceId -like 'ROOT\SPEAKERTOMIC*' })
  $output += ($devs | ForEach-Object { "dev: $($_.Status) $($_.FriendlyName) [$($_.InstanceId)]" })
  $output | Out-File -FilePath $log -Encoding utf8
  if ($devs.Count -gt 0) { Set-Content -Path $res -Value 'OK' -Encoding ascii }
  else { Set-Content -Path $res -Value 'NODEV' -Encoding ascii }
} catch {
  $msg = ($_ | Out-String)
  $ex = $_.Exception
  while ($ex) { $msg += "TYPE=$($ex.GetType().Name) NATIVE=$($ex.NativeErrorCode) MSG=$($ex.Message)`r`n"; $ex = $ex.InnerException }
  ($output + $msg) | Out-File -FilePath $log -Encoding utf8
  Set-Content -Path $res -Value 'ERR' -Encoding ascii
}
"#;
    let script = TEMPLATE
        .replace("__RES__", &res_s)
        .replace("__LOG__", &log_s)
        .replace("__INF__", &inf_s)
        .replace("__CER__", &cer_s);
    std::fs::write(&script_file, script)?;

    let params = format!(
        "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{}\"",
        script_file.display()
    );
    run_elevated("powershell.exe", &params)?;

    for _ in 0..180 {
        if result_file.exists() {
            let status = std::fs::read_to_string(&result_file).unwrap_or_default();
            let detail = std::fs::read_to_string(&log_file).unwrap_or_default();
            let summary = detail.lines().rev().take(5).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ");
            if status.trim() == "OK" {
                return Ok(format!(
                    "自研驱动包安装成功！日志：{}",
                    if summary.is_empty() { "已提交 PnP 管理器".into() } else { summary }
                ));
            }
            bail!("自研驱动安装未完成（{status}）：{}", if summary.is_empty() { "请确认已开启测试签名".into() } else { summary });
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    bail!("等待安装结果超时：请确认是否完成了 UAC 管理员确认")
}

/// Enable Windows test signing (`bcdedit /set testsigning on`) and schedule a reboot in 45s
/// (user can cancel with `shutdown /a`). Requires UAC approval; Secure Boot must be disabled.
pub fn enable_testsigning_and_reboot() -> Result<String> {
    let params = "/c bcdedit /set testsigning on && shutdown /r /t 45 /c \"SpeakerToMic: test signing enabled, reboot in 45s (run shutdown /a to cancel)\"";
    run_elevated("cmd.exe", params)?;
    Ok("已提交开启测试签名（请在 UAC 弹窗中确认）。确认后系统将在 45 秒后重启；如需取消可运行 shutdown /a。".into())
}

fn run_elevated(exe: &str, params: &str) -> Result<()> {
    let exe_w: Vec<u16> = exe.encode_utf16().chain(std::iter::once(0)).collect();
    let op_w: Vec<u16> = "runas".encode_utf16().chain(std::iter::once(0)).collect();
    let params_w: Vec<u16> = params.encode_utf16().chain(std::iter::once(0)).collect();
    let ret = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op_w.as_ptr(),
            exe_w.as_ptr(),
            params_w.as_ptr(),
            std::ptr::null(),
            SW_HIDE,
        )
    };
    if (ret as isize) <= 32 {
        bail!("提权执行失败（可能取消了 UAC 授权）");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_driver_package_is_complete() {
        let cursor = std::io::Cursor::new(super::EMBEDDED_DRIVER_ZIP);
        let mut archive = zip::ZipArchive::new(cursor).expect("内置驱动包不是合法 zip");
        let names: Vec<String> = (0..archive.len())
            .map(|i| archive.by_index(i).unwrap().name().to_string())
            .collect();
        for ext in [".sys", ".inf", ".cat", ".cer"] {
            assert!(
                names.iter().any(|n| n.ends_with(ext)),
                "内置驱动包缺少 {ext} 文件：{names:?}"
            );
        }
    }
}
