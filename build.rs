fn main() {
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    let sha = std::env::var("GITHUB_SHA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().chars().take(7).collect::<String>())
        .or_else(|| {
            std::process::Command::new("git")
                .args(["rev-parse", "--short", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "local".to_string());
    let date = std::process::Command::new("git")
        .args(["show", "-s", "--format=%cs", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=VELOCITY_BUILD_SHA={sha}");
    println!("cargo:rustc-env=VELOCITY_BUILD_DATE={date}");

    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR not set");
            let ico_path = std::path::Path::new(&out_dir).join("velocity.ico");
            write_ico(&ico_path);

            let manifest = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0" xmlns:asmv3="urn:schemas-microsoft-com:asm.v3">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="*" name="Velocity.DownloadManager" type="win32"/>
  <description>Velocity Download Manager</description>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <asmv3:application>
    <asmv3:windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </asmv3:windowsSettings>
  </asmv3:application>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
</assembly>"#;

            let mut res = winresource::WindowsResource::new();
            res.set_icon(ico_path.to_str().expect("invalid ico path"));
            res.set_manifest(manifest);
            res.set("ProductName", "Velocity");
            res.set("FileDescription", "Velocity Download Manager");
            res.set("OriginalFilename", "Velocity.exe");
            res.set("LegalCopyright", "Copyright (c) 2026 Velocity");
            if let Err(err) = res.compile() {
                println!("cargo:warning=winresource failed: {err}");
            }
        }
    }
}

#[cfg(windows)]
fn write_ico(path: &std::path::Path) {
    let size: u32 = 32;
    let mut pixels = vec![0u8; (size * size * 4) as usize];

    let set_px = |buf: &mut [u8], x: i32, y: i32, r: u8, g: u8, b: u8, a: u8| {
        if x < 0 || y < 0 || x >= size as i32 || y >= size as i32 {
            return;
        }
        let by = (size as i32 - 1 - y) as usize;
        let idx = (by * size as usize + x as usize) * 4;
        if a == 255 {
            buf[idx] = b;
            buf[idx + 1] = g;
            buf[idx + 2] = r;
            buf[idx + 3] = a;
        } else if a > 0 {
            let af = a as f32 / 255.0;
            let inv = 1.0 - af;
            buf[idx] = (b as f32 * af + buf[idx] as f32 * inv) as u8;
            buf[idx + 1] = (g as f32 * af + buf[idx + 1] as f32 * inv) as u8;
            buf[idx + 2] = (r as f32 * af + buf[idx + 2] as f32 * inv) as u8;
            buf[idx + 3] = (a as f32 + buf[idx + 3] as f32 * inv).min(255.0) as u8;
        }
    };

    let cx = 15.0f32;
    let cy = 14.0f32;
    let rad = 11.2f32;
    for y in 0..32i32 {
        for x in 0..32i32 {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            if d <= rad + 0.6 {
                let edge_a = ((rad + 0.6 - d).clamp(0.0, 1.0) * 255.0) as u8;
                let nx = dx / rad;
                let ny = dy / rad;
                let light = (1.0 - ((nx + 0.35).powi(2) + (ny + 0.35).powi(2)).sqrt() * 0.55)
                    .clamp(0.25, 1.0);
                let land_val = (nx * 3.1 + ny * 1.9).sin() + (ny * 4.0 - nx * 2.2).cos() * 0.6;
                let (mut r, mut g, mut b) = if land_val > 0.35 {
                    (58.0, 185.0, 82.0)
                } else {
                    (28.0, 118.0, 218.0)
                };
                r *= light;
                g *= light;
                b *= light;
                if d > rad - 1.0 {
                    r *= 0.45;
                    g *= 0.45;
                    b *= 0.55;
                }
                set_px(
                    &mut pixels,
                    x,
                    y,
                    r.clamp(0.0, 255.0) as u8,
                    g.clamp(0.0, 255.0) as u8,
                    b.clamp(0.0, 255.0) as u8,
                    edge_a,
                );
            }
        }
    }

    for y in 12..30i32 {
        for x in 3..30i32 {
            let in_shaft = (18..=24).contains(&y) && (4..=19).contains(&x);
            let head_dy = (y - 21).abs();
            let in_head = (17..=29).contains(&x) && head_dy <= (29 - x) * 9 / 12;
            if in_shaft || in_head {
                let border = (in_shaft && (y == 18 || y == 24 || x == 4))
                    || (in_head && (head_dy >= (28 - x) * 9 / 12 || x == 17 && (y < 18 || y > 24)));
                if border {
                    set_px(&mut pixels, x, y, 8, 60, 16, 255);
                } else {
                    let t = (y - 14) as f32 / 14.0;
                    let g = (225.0 - t * 65.0).clamp(110.0, 235.0) as u8;
                    let r = (70.0 - t * 40.0).clamp(18.0, 90.0) as u8;
                    set_px(&mut pixels, x, y, r, g, 35, 255);
                }
            }
        }
    }

    let and_mask_size = (size * size / 8) as usize;
    let dib_header_size: u32 = 40;
    let image_size = dib_header_size + pixels.len() as u32 + and_mask_size as u32;

    let mut ico = Vec::with_capacity(6 + 16 + image_size as usize);
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.push(size as u8);
    ico.push(size as u8);
    ico.push(0);
    ico.push(0);
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    ico.extend_from_slice(&image_size.to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&dib_header_size.to_le_bytes());
    ico.extend_from_slice(&(size as i32).to_le_bytes());
    ico.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    ico.extend_from_slice(&0u32.to_le_bytes());
    ico.extend_from_slice(&((pixels.len() + and_mask_size) as u32).to_le_bytes());
    ico.extend_from_slice(&0i32.to_le_bytes());
    ico.extend_from_slice(&0i32.to_le_bytes());
    ico.extend_from_slice(&0u32.to_le_bytes());
    ico.extend_from_slice(&0u32.to_le_bytes());
    ico.extend_from_slice(&pixels);
    ico.resize(ico.len() + and_mask_size, 0);

    std::fs::write(path, ico).expect("failed to write velocity.ico");
}
