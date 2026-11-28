//! ## FileTransferActivity
//!
//! `filetransfer_activity` is the module which implements the Filetransfer activity, which is the main activity afterall

// locals
use std::path::PathBuf;

use super::{FileTransferActivity, LogLevel};

impl FileTransferActivity {
    /// Create a symlink named `name` pointing to `target` via the active tab's pane.
    ///
    /// The target is saved exactly as typed: it can be absolute, relative to the folder of the link
    /// and it doesn't need to exist.
    pub(crate) fn action_symlink(&mut self, name: String, target: String) {
        let link_path = PathBuf::from(name.as_str());
        let target_path = PathBuf::from(target.as_str());
        match self
            .browser
            .fs_pane_mut()
            .fs
            .symlink(link_path.as_path(), target_path.as_path())
        {
            Ok(_) => {
                self.log(
                    LogLevel::Info,
                    format!("Created symlink at {name}, pointing to {target}"),
                );
            }
            Err(err) => {
                self.log_and_alert(
                    LogLevel::Error,
                    format!("Could not create symlink pointing to {target}: {err}"),
                );
            }
        }
    }
}
