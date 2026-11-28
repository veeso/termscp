//! ## FileTransferActivity
//!
//! `filetransfer_activity` is the module which implements the Filetransfer activity, which is the main activity afterall

// locals
use std::path::PathBuf;

use super::{
    File, FileTransferActivity, LogLevel, Msg, PendingActionMsg, SelectedFile, TransferOpts,
    TransferPayload, retarget_queue,
};
use crate::host::HostBridge;
use crate::utils::path::{join_path, join_remote};

enum GetFileToReplaceResult {
    Replace(Vec<(File, PathBuf)>),
    Cancel,
}

/// Result of getting files to transfer with overwrites.
///
/// - FilesToTransfer: files to transfer.
/// - Cancel: user cancelled the operation.
pub(crate) enum TransferFilesWithOverwritesResult {
    FilesToTransfer(Vec<(File, PathBuf)>),
    Cancel,
}

/// Decides whether to check file existence on host bridge or remote side.
pub(crate) enum CheckFileExists {
    HostBridge,
    Remote,
}

/// Options for all files replacement.
///
/// - ReplaceAll: user wants to replace all files.
/// - SkipAll: user wants to skip all files.
/// - Unset: no option set yet.
enum AllOpts {
    ReplaceAll,
    SkipAll,
    Unset,
}

impl FileTransferActivity {
    pub(crate) fn action_saveas(&mut self, input: String) {
        if self.is_local_tab() {
            self.local_send_file(TransferOpts::default().save_as(Some(input)));
        } else {
            self.remote_recv_file(TransferOpts::default().save_as(Some(input)));
        }
    }

    pub(crate) fn action_transfer_file(&mut self) {
        if self.is_local_tab() {
            self.local_send_file(TransferOpts::default());
        } else {
            self.remote_recv_file(TransferOpts::default());
        }
    }

    fn local_send_file(&mut self, opts: TransferOpts) {
        let wrkdir: PathBuf = self.remote().wrkdir.clone();
        match self.get_local_selected_entries() {
            SelectedFile::One(entry) => {
                let file_to_check =
                    Self::transfer_destination(&wrkdir, &entry, opts.save_as.as_deref(), true);
                if self.config().get_prompt_on_file_replace()
                    && self.file_exists(file_to_check.as_path(), false)
                    && !self
                        .should_replace_file(opts.save_as.clone().unwrap_or_else(|| entry.name()))
                {
                    // Do not replace
                    return;
                }
                if let Err(err) = self.filetransfer_send(
                    TransferPayload::Any(entry),
                    wrkdir.as_path(),
                    opts.save_as,
                ) {
                    {
                        self.log_and_alert(
                            LogLevel::Error,
                            format!("Could not upload file: {err}"),
                        );
                    }
                }
            }
            SelectedFile::Many(entries) => {
                // With a typed name, every marked file goes into that folder under its own name
                let entries = match opts.save_as {
                    Some(save_as) => retarget_queue(entries, &join_remote(&wrkdir, save_as), true),
                    None => entries,
                };
                // Iter files
                let TransferFilesWithOverwritesResult::FilesToTransfer(entries) =
                    self.get_files_to_transfer_with_overwrites(entries, CheckFileExists::Remote)
                else {
                    debug!("User cancelled file transfer due to overwrites");
                    return;
                };
                if let Err(err) = self.filetransfer_send(
                    TransferPayload::TransferQueue(entries),
                    wrkdir.as_path(),
                    None,
                ) {
                    {
                        self.log_and_alert(
                            LogLevel::Error,
                            format!("Could not upload file: {err}"),
                        );
                    }
                } else {
                    // clear selection
                    self.host_bridge_mut().clear_queue();
                    self.reload_host_bridge_filelist();
                }
            }
            SelectedFile::None => {}
        }
    }

    fn remote_recv_file(&mut self, opts: TransferOpts) {
        let wrkdir: PathBuf = self.host_bridge().wrkdir.clone();
        match self.get_remote_selected_entries() {
            SelectedFile::One(entry) => {
                let file_to_check = Self::transfer_destination(
                    &wrkdir,
                    &entry,
                    opts.save_as.as_deref(),
                    self.host_bridge_is_remote(),
                );
                if self.config().get_prompt_on_file_replace()
                    && self.file_exists(file_to_check.as_path(), true)
                    && !self
                        .should_replace_file(opts.save_as.clone().unwrap_or_else(|| entry.name()))
                {
                    return;
                }
                if let Err(err) = self.filetransfer_recv(
                    TransferPayload::Any(entry),
                    wrkdir.as_path(),
                    opts.save_as,
                ) {
                    {
                        self.log_and_alert(
                            LogLevel::Error,
                            format!("Could not download file: {err}"),
                        );
                    }
                }
            }
            SelectedFile::Many(entries) => {
                // With a typed name, every marked file goes into that folder under its own name
                let entries = match opts.save_as {
                    Some(save_as) => {
                        let remote_dest = self.host_bridge_is_remote();
                        retarget_queue(
                            entries,
                            &join_path(&wrkdir, save_as, remote_dest),
                            remote_dest,
                        )
                    }
                    None => entries,
                };
                let TransferFilesWithOverwritesResult::FilesToTransfer(entries) = self
                    .get_files_to_transfer_with_overwrites(entries, CheckFileExists::HostBridge)
                else {
                    debug!("User cancelled file transfer due to overwrites");
                    return;
                };

                if let Err(err) = self.filetransfer_recv(
                    TransferPayload::TransferQueue(entries),
                    wrkdir.as_path(),
                    None,
                ) {
                    {
                        self.log_and_alert(
                            LogLevel::Error,
                            format!("Could not download file: {err}"),
                        );
                    }
                } else {
                    // clear selection
                    self.remote_mut().clear_queue();
                    // reload remote
                    self.reload_remote_filelist();
                }
            }
            SelectedFile::None => {}
        }
    }

    /// Set pending transfer into storage
    pub(crate) fn should_replace_file(&mut self, file_name: String) -> bool {
        self.mount_radio_replace(&file_name);
        // Wait for answer
        trace!("Asking user whether he wants to replace file {}", file_name);
        if matches!(
            self.wait_for_pending_msg(&[
                Msg::PendingAction(PendingActionMsg::ReplaceCancel),
                Msg::PendingAction(PendingActionMsg::ReplaceOverwrite),
                Msg::PendingAction(PendingActionMsg::ReplaceSkip),
                Msg::PendingAction(PendingActionMsg::ReplaceSkipAll),
                Msg::PendingAction(PendingActionMsg::ReplaceOverwriteAll),
            ]),
            Msg::PendingAction(
                PendingActionMsg::ReplaceOverwrite | PendingActionMsg::ReplaceOverwriteAll
            )
        ) {
            trace!("User wants to replace file");
            self.umount_radio_replace();
            true
        } else {
            trace!("The user doesn't want replace file");
            self.umount_radio_replace();
            false
        }
    }

    /// Get files to replace
    fn get_files_to_replace(&mut self, files: Vec<(File, PathBuf)>) -> GetFileToReplaceResult {
        // keep only files the user want to replace
        let mut files_to_replace = vec![];
        let mut all_opts = AllOpts::Unset;
        for (file, p) in files {
            // Check for all opts
            match all_opts {
                AllOpts::ReplaceAll => {
                    trace!(
                        "User wants to replace all files, including file {}",
                        file.name()
                    );
                    files_to_replace.push((file, p));
                    continue;
                }
                AllOpts::SkipAll => {
                    trace!(
                        "User wants to skip all files, including file {}",
                        file.name()
                    );
                    continue;
                }
                AllOpts::Unset => {}
            }

            let file_name = file.name();
            self.mount_radio_replace(&file_name);

            // Wait for answer
            match self.wait_for_pending_msg(&[
                Msg::PendingAction(PendingActionMsg::ReplaceCancel),
                Msg::PendingAction(PendingActionMsg::ReplaceOverwrite),
                Msg::PendingAction(PendingActionMsg::ReplaceSkip),
                Msg::PendingAction(PendingActionMsg::ReplaceSkipAll),
                Msg::PendingAction(PendingActionMsg::ReplaceOverwriteAll),
            ]) {
                Msg::PendingAction(PendingActionMsg::ReplaceCancel) => {
                    trace!("The user cancelled the replace operation");
                    self.umount_radio_replace();
                    return GetFileToReplaceResult::Cancel;
                }
                Msg::PendingAction(PendingActionMsg::ReplaceOverwrite) => {
                    trace!("User wants to replace file {}", file_name);
                    files_to_replace.push((file, p));
                }
                Msg::PendingAction(PendingActionMsg::ReplaceOverwriteAll) => {
                    trace!(
                        "User wants to replace all files from now on, including file {}",
                        file_name
                    );
                    files_to_replace.push((file, p));
                    all_opts = AllOpts::ReplaceAll;
                }
                Msg::PendingAction(PendingActionMsg::ReplaceSkip) => {
                    trace!("The user skipped file {}", file_name);
                }
                Msg::PendingAction(PendingActionMsg::ReplaceSkipAll) => {
                    trace!(
                        "The user skipped all files from now on, including file {}",
                        file_name
                    );
                    all_opts = AllOpts::SkipAll;
                }
                _ => {}
            }
            self.umount_radio_replace();
        }

        GetFileToReplaceResult::Replace(files_to_replace)
    }

    /// Get the files to transfer with overwrites.
    ///
    /// Existing and unexisting files are splitted, and only existing files are prompted for replacement.
    pub(crate) fn get_files_to_transfer_with_overwrites(
        &mut self,
        files: Vec<(File, PathBuf)>,
        file_exists: CheckFileExists,
    ) -> TransferFilesWithOverwritesResult {
        if !self.config().get_prompt_on_file_replace() {
            return TransferFilesWithOverwritesResult::FilesToTransfer(files);
        }

        // unzip between existing and non-existing files
        let fs = match file_exists {
            CheckFileExists::Remote => self.browser.remote_pane_mut().fs.as_mut(),
            CheckFileExists::HostBridge => self.browser.local_pane_mut().fs.as_mut(),
        };
        let (existing_files, new_files) = partition_by_existence(fs, files);

        // filter only files to replace
        let existing_files = match self.get_files_to_replace(existing_files) {
            GetFileToReplaceResult::Replace(files) => files,
            GetFileToReplaceResult::Cancel => {
                return TransferFilesWithOverwritesResult::Cancel;
            }
        };

        // merge back
        TransferFilesWithOverwritesResult::FilesToTransfer(
            existing_files.into_iter().chain(new_files).collect(),
        )
    }
}

/// Splits queued transfers into those whose target already exists on `fs` and those that don't.
///
/// Each queued `PathBuf` is already the full target path the transfer writes to,
/// so it is checked as-is, without appending the file name again.
#[expect(
    clippy::type_complexity,
    reason = "a one-off alias for the queue entries would add nothing"
)]
fn partition_by_existence(
    fs: &mut dyn HostBridge,
    files: Vec<(File, PathBuf)>,
) -> (Vec<(File, PathBuf)>, Vec<(File, PathBuf)>) {
    files
        .into_iter()
        .partition(|(_, dest_path)| fs.exists(dest_path).unwrap_or_default())
}

#[cfg(test)]
mod test {
    use pretty_assertions::assert_eq;
    use tempfile::TempDir;

    use super::*;
    use crate::host::Localhost;
    use crate::utils::test_helpers::{make_dir_at, make_file_at, make_fsentry};

    #[test]
    fn should_partition_queued_transfers_by_target_existence() {
        let dest = TempDir::new().unwrap();
        make_file_at(dest.path(), "a.txt").unwrap();
        make_dir_at(dest.path(), "dir").unwrap();
        let mut fs = Localhost::new(dest.path().to_path_buf()).unwrap();

        // queued targets are full paths (`<dest>/<name>`), as built by the transfer queue
        let existing_file = (make_fsentry("/src/a.txt", false), dest.path().join("a.txt"));
        let existing_dir = (make_fsentry("/src/dir", true), dest.path().join("dir"));
        let missing = (make_fsentry("/src/b.txt", false), dest.path().join("b.txt"));

        let (existing, new) = partition_by_existence(
            &mut fs,
            vec![existing_file.clone(), existing_dir.clone(), missing.clone()],
        );

        assert_eq!(existing, vec![existing_file, existing_dir]);
        assert_eq!(new, vec![missing]);
    }
}
