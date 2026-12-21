use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;
use tokio::fs;
use url::Url;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

const RTSP_PORT: u16 = 554;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraConfig {
    pub cameras: Vec<Camera>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    pub id: String,
    pub name: String,
    pub connection: CameraConnection,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraConnection {
    pub main_stream: Url,
    pub sub_stream: Url,
}

pub async fn load_cameras(path: &Path) -> Result<CameraConfig> {
    let content = fs::read_to_string(path)
        .await
        .with_context(|| format!("failed to read `{}`", path.display()))?;

    let config: CameraConfig = serde_yaml::from_str(&content)
        .with_context(|| format!("failed to parse `{}`", path.display()))?;

    validate(&config)?;

    Ok(config)
}

fn validate(config: &CameraConfig) -> Result<()> {
    if config.cameras.is_empty() {
        bail!("no cameras are configured");
    }

    let mut ids = HashSet::new();

    for camera in &config.cameras {
        if !ids.insert(camera.id.as_str()) {
            bail!("duplicate camera id `{}`", camera.id);
        }

        validate_stream(&camera.id, "main_stream", &camera.connection.main_stream)?;
        validate_stream(&camera.id, "sub_stream", &camera.connection.sub_stream)?;

        if camera.connection.main_stream == camera.connection.sub_stream {
            bail!(
                "camera `{}` has identical main and sub stream URLs",
                camera.id
            );
        }
    }

    Ok(())
}

fn validate_stream(camera_id: &str, stream: &str, url: &Url) -> Result<()> {
    if !matches!(url.scheme(), "rtsp" | "rtsps") {
        bail!(
            "camera `{camera_id}` uses an unsupported {stream} scheme: `{}`",
            url.scheme()
        );
    }

    if url.host_str().is_none() {
        bail!("camera `{camera_id}` has no host in its {stream} URL");
    }

    Ok(())
}

pub async fn check_cameras(config: &CameraConfig) -> Result<()> {
    for camera in &config.cameras {
        check_stream(&camera.id, "main_stream", &camera.connection.main_stream).await?;
        check_stream(&camera.id, "sub_stream", &camera.connection.sub_stream).await?;
    }

    Ok(())
}

async fn check_stream(camera_id: &str, stream: &str, url: &Url) -> Result<()> {
    let host = url.host_str().expect("host was validated");
    let port = url.port().unwrap_or(RTSP_PORT);

    let connected = tokio::time::timeout(
        CONNECT_TIMEOUT,
        tokio::net::TcpStream::connect((host, port)),
    )
    .await;

    match connected {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(error)) => {
            bail!("camera `{camera_id}` {stream} at {host}:{port} is unreachable: {error}")
        }
        Err(_) => bail!(
            "camera `{camera_id}` {stream} at {host}:{port} timed out after {} seconds",
            CONNECT_TIMEOUT.as_secs()
        ),
    }
}
