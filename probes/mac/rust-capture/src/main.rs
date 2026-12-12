// usage: capture-spike <browser> <page-url> <frames> <hashes.json>
use base64::Engine;
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
use chromiumoxide::cdp::browser_protocol::page::{CaptureScreenshotFormat, CaptureScreenshotParams};
use futures::StreamExt;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let config = BrowserConfig::builder()
        .chrome_executable(&a[1])
        .arg("disable-partial-raster")
        .arg("hide-scrollbars")
        .window_size(1920, 1080)
        .viewport(None)
        .user_data_dir(std::env::current_dir()?.join(format!("profile-{}", std::process::id())))
        .build()?;
    let (mut browser, mut handler) = Browser::launch(config).await?;
    tokio::spawn(async move { while handler.next().await.is_some() {} });
    let page = browser.new_page("about:blank").await?;
    page.execute(SetDeviceMetricsOverrideParams::new(1920, 1080, 1.0, false)).await?;
    page.goto(a[2].as_str()).await?;
    let deadline = Instant::now() + Duration::from_secs(30);
    while !page.evaluate("typeof window.__seek === 'function'").await?.into_value::<bool>()? {
        assert!(Instant::now() < deadline, "scene never became ready");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let shot = CaptureScreenshotParams::builder()
        .format(CaptureScreenshotFormat::Png)
        .optimize_for_speed(true)
        .build();
    let frames: usize = a[3].parse()?;
    let mut hashes = Vec::new();
    let t0 = Instant::now();
    for i in 0..frames {
        page.evaluate(format!("__seek({})", ((i + 1) as f64 * 1000.0) / 60.0)).await?;
        page.execute(shot.clone()).await?;
        let r = page.execute(shot.clone()).await?;
        let data: &[u8] = r.result.data.as_ref();
        let png = base64::engine::general_purpose::STANDARD.decode(data)?;
        if i % 100 == 99 { std::fs::write(format!("rf-{i:05}.png"), &png)?; }
        hashes.push(Sha256::digest(&png).iter().map(|b| format!("{b:02x}")).collect::<String>());
    }
    println!("{frames} frames in {:.1}s ({:.1} fps)", t0.elapsed().as_secs_f64(), frames as f64 / t0.elapsed().as_secs_f64());
    std::fs::write(&a[4], serde_json::to_string(&hashes)?)?;
    browser.close().await?;
    browser.wait().await?;
    Ok(())
}
