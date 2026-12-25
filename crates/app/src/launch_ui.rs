//! "Launch in UE5" on the top bar (T-614, DEC-391): waits until the project's
//! scene package holds the committed document, also with the automatic
//! updates off, then starts the UE host on it.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::App;
use eframe::egui;

/// The UE host's program.
const HOST: &str = "ArchVizHost.exe";

/// Where the host may be, and the launch that waits.
pub(crate) struct Launch {
    /// In the order they are tried.
    pub places: Vec<PathBuf>,
    /// The host to start and the project whose package is being written.
    waiting: Option<(PathBuf, PathBuf)>,
}

impl Default for Launch {
    fn default() -> Launch {
        let app = std::env::current_exe().unwrap_or_default();
        Launch {
            places: places(&app),
            waiting: None,
        }
    }
}

/// Where the host is beside the program `app`: installed, `viewer` next to
/// the app's folder; built from source, `target\ue\Windows`.
fn places(app: &Path) -> Vec<PathBuf> {
    let Some(base) = app.parent().and_then(Path::parent) else {
        return Vec::new();
    };
    vec![
        base.join("viewer").join(HOST),
        base.join("ue").join("Windows").join(HOST),
    ]
}

/// Starts `host` on the scene package in `folder`.
fn start(host: &Path, folder: &Path) -> std::io::Result<()> {
    let folder = std::path::absolute(folder)?;
    // Unreal reads its own command line: the quotes go around the value, not
    // around the whole argument.
    Command::new(host)
        .raw_arg(format!("-ArchVizPackage=\"{}\"", folder.display()))
        .spawn()
        .map(drop)
}

impl App {
    pub(crate) fn launch_button(&mut self, ui: &mut egui::Ui) {
        let idle = self.frame.launch.waiting.is_none();
        if ui
            .add_enabled(idle, egui::Button::new("Launch in UE5"))
            .on_hover_text("Open this project in the walk-through viewer")
            .on_disabled_hover_text("Waiting for the scene package")
            .clicked()
        {
            self.launch();
        }
    }

    fn launch(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let places = &self.frame.launch.places;
        let Some(host) = places.iter().find(|p| p.is_file()) else {
            let looked: Vec<String> = places.iter().map(|p| p.display().to_string()).collect();
            self.message = format!(
                "No UE5 viewer found: install ArchViz with its installer and start that, or run \
                 `cargo xtask ue-build` in its source folder. Looked for {}",
                looked.join(" and ")
            );
            return;
        };
        let host = host.clone();
        session.ask_for_package();
        self.frame.launch.waiting = Some((host, session.dir().to_path_buf()));
        self.message =
            "Writing the scene package; the UE5 viewer starts when it is done.".to_string();
    }

    /// Starts the host once the package it waits for is written. A launch
    /// goes with its project.
    pub(crate) fn poll_launch(&mut self, ctx: &egui::Context) {
        let Some((host, project)) = &self.frame.launch.waiting else {
            return;
        };
        let Some(session) = self.session.as_ref().filter(|s| s.dir() == project) else {
            self.frame.launch.waiting = None;
            return;
        };
        let Some(written) = session.asked_package() else {
            // The package's thread wakes nothing.
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        };
        let folder = session.package_folder();
        self.message = match written.map(|()| start(host, &folder)) {
            Ok(Ok(())) => format!("Started the UE5 viewer on {}", folder.display()),
            Ok(Err(e)) => format!(
                "UE5 was not started: {} would not start: {e}",
                host.display()
            ),
            Err(why) => {
                format!("UE5 was not started, the scene package could not be written: {why}")
            }
        };
        self.frame.launch.waiting = None;
    }
}

#[cfg(test)]
mod tests;
