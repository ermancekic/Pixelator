//! Where this executable finds the editor and keeps its projects.
use std::path::{Path, PathBuf};

pub struct Folders {
    pub web: PathBuf,
    pub data: PathBuf,
}

/// A release has the editor in `web` beside the executable and its projects in the user's own folder, so an update
/// replaces the one without touching the other. In the repository both lie in its folder.
pub fn folders() -> Folders {
    if std::env::var_os("PIXELATOR_ROOT").is_none()
        && let Some(web) = web_beside_executable()
    {
        return Folders {
            web,
            data: user_data_dir(),
        };
    }
    match repository_dir() {
        Some(root) => Folders {
            web: root.join("dist").join("web"),
            data: root.join("data"),
        },
        None => Folders {
            web: PathBuf::from("web"),
            data: user_data_dir(),
        },
    }
}

fn executable() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    // macOS reports the link a program was started through; Windows would only gain a \\?\ prefix.
    Some(if cfg!(unix) {
        exe.canonicalize().unwrap_or(exe)
    } else {
        exe
    })
}

fn web_beside_executable() -> Option<PathBuf> {
    let web = executable()?.parent()?.join("web");
    web.join("index.html").is_file().then_some(web)
}

/// The repository folder: PIXELATOR_ROOT, else the folder above the executable's target directory, else the folder
/// this crate was built in.
fn repository_dir() -> Option<PathBuf> {
    if let Ok(root) = std::env::var("PIXELATOR_ROOT") {
        return Some(PathBuf::from(root));
    }
    let looks_like_root =
        |dir: &Path| dir.join("skills").is_dir() && dir.join("package.json").is_file();
    if let Some(root) = executable().and_then(|exe| {
        exe.ancestors()
            .skip(1)
            .find(|dir| looks_like_root(dir))
            .map(Path::to_path_buf)
    }) {
        return Some(root);
    }
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    looks_like_root(&built).then(|| built.canonicalize().unwrap_or(built))
}

/// The folder for application data the platform gives every user.
fn user_data_dir() -> PathBuf {
    let folder = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        folder("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        folder("HOME").map(|home| home.join("Library").join("Application Support"))
    } else {
        folder("XDG_DATA_HOME")
            .or_else(|| folder("HOME").map(|home| home.join(".local").join("share")))
    };
    base.map_or_else(|| PathBuf::from("data"), |base| base.join("Pixelator"))
}
