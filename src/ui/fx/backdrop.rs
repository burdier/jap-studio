//! Local patch-bay appearance. No file paths or image bytes enter the project.
use crate::ui::DawApp;
use gpui::{AppContext, Context, Image, ImageFormat, RenderImage};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
pub(in crate::ui) enum Surface {
    #[default]
    Wood,
    Plain,
    Photo(PathBuf),
}
#[derive(Serialize, Deserialize)]
pub(in crate::ui) struct Backdrop {
    pub surface: Surface,
    pub opacity: u8,
    #[serde(skip)]
    pub image: Option<Arc<RenderImage>>,
}
impl Default for Backdrop {
    fn default() -> Self {
        Self {
            surface: Surface::Wood,
            opacity: 100,
            image: None,
        }
    }
}
fn config() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("hay-daw/cables.json"))
}
fn read_image(path: &Path) -> Result<Image, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > 16 * 1024 * 1024 {
        return Err("PNG / JPEG · 16 MB max".into());
    }
    let data = fs::read(path).map_err(|e| e.to_string())?;
    let format = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        ImageFormat::Png
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        ImageFormat::Jpeg
    } else {
        return Err("PNG / JPEG".into());
    };
    Ok(Image::from_bytes(format, data))
}
impl Backdrop {
    pub(super) fn load(cx: &mut Context<DawApp>) -> Self {
        let mut saved = config()
            .and_then(|path| fs::read(path).ok())
            .and_then(|data| serde_json::from_slice::<Self>(&data).ok())
            .unwrap_or_default();
        saved.opacity = saved.opacity.clamp(20, 100);
        if let Surface::Photo(path) = &saved.surface {
            decode(path.clone(), false, cx);
        }
        saved
    }
    fn save(&self) -> Result<(), String> {
        let path = config().ok_or("Missing config directory")?;
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(path, serde_json::to_vec(self).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())
    }
}
fn decode(path: PathBuf, chosen: bool, cx: &mut Context<DawApp>) {
    let renderer = cx.svg_renderer();
    let input = path.clone();
    let work = cx.background_spawn(async move {
        read_image(&input)?
            .to_image_data(renderer)
            .map_err(|e| e.to_string())
    });
    cx.spawn(async move |this, cx| {
        let result = work.await;
        let _ = this.update(cx, |this, cx| {
            if !chosen && this.fx.backdrop.surface != Surface::Photo(path.clone()) {
                return;
            }
            match result {
                Ok(image) => {
                    this.fx.backdrop.image = Some(image);
                    this.fx.backdrop.surface = Surface::Photo(path);
                    if chosen {
                        this.fx.backdrop.opacity = 60;
                        this.persist_backdrop();
                    }
                }
                Err(e) => {
                    if !chosen {
                        this.fx.backdrop = Backdrop::default();
                    }
                    this.status_message = format!("{} · {e}", this.tr("ports.background"));
                }
            }
            cx.notify();
        });
    })
    .detach();
}
impl DawApp {
    fn persist_backdrop(&mut self) {
        if let Err(e) = self.fx.backdrop.save() {
            self.status_message = e;
        }
    }
    pub(in crate::ui) fn change_backdrop(&mut self, key: &str, cx: &mut Context<Self>) {
        match key {
            "ports.background" => {
                let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some("PNG / JPEG".into()),
                });
                cx.spawn(async move |this, cx| {
                    let paths = prompt.await;
                    let _ = this.update(cx, |this, cx| match paths {
                        Ok(Ok(Some(paths))) => {
                            if let Some(path) = paths.into_iter().next() {
                                decode(path, true, cx);
                            }
                        }
                        Ok(Ok(None)) => {}
                        _ => this.status_message = this.tr("ports.image_error").into(),
                    });
                })
                .detach();
                return;
            }
            "ports.wood" => self.fx.backdrop = Backdrop::default(),
            "ports.plain" => {
                self.fx.backdrop = Backdrop {
                    surface: Surface::Plain,
                    ..Default::default()
                }
            }
            "ports.opacity" => {
                self.fx.backdrop.opacity = match self.fx.backdrop.opacity {
                    100 => 80,
                    80 => 60,
                    60 => 40,
                    40 => 20,
                    _ => 100,
                }
            }
            _ => return,
        }
        self.persist_backdrop();
    }
}
