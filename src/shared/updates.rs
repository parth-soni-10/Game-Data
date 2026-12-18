use super::*;

impl Shared {
    pub fn check_updates(&self) {
        self.check_updates_with(|job| {
            thread::Builder::new()
                .name("update-check".into())
                .spawn(job)
        });
    }

    pub(super) fn check_updates_with<F>(&self, spawn: F)
    where
        F: FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<thread::JoinHandle<()>>,
    {
        if let Ok(mut status) = self.update_status.lock() {
            *status = "Checking for updates…".into();
        }
        let update = self.update.clone();
        let status = self.update_status.clone();
        let job: Box<dyn FnOnce() + Send> = Box::new(move || {
            let message = match updater::check() {
                Ok(Some(info)) => {
                    let version = info.version.clone();
                    if let Ok(mut slot) = update.lock() {
                        *slot = Some(info);
                    }
                    format!("Update {version} available")
                }
                Ok(None) => "Game Hours is up to date".into(),
                Err(err) => err,
            };
            if let Ok(mut guard) = status.lock() {
                *guard = message;
            }
        });
        if let Err(err) = spawn(job) {
            warn!("update check did not start: {err}");
            if let Ok(mut guard) = self.update_status.lock() {
                *guard = format!("Update check failed: could not start the check ({err})");
            }
        }
    }

    pub fn update_info(&self) -> Option<UpdateInfo> {
        self.update.lock().ok().and_then(|guard| guard.clone())
    }

    pub fn update_status(&self) -> String {
        self.update_status
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|_| "Update status unavailable".into())
    }

    pub fn install_update(&self) -> Result<(), String> {
        let info = self
            .update_info()
            .ok_or_else(|| "No update available".to_string())?;
        let downloaded = updater::download(&info)?;
        updater::install_and_restart(&downloaded)
    }

    pub fn open_data_folder(&self) {
        let _ = open::that(&self.paths.root);
    }

    /// The web dashboard link with this device's key, or `None` when there is
    /// no key yet.
    pub fn web_dashboard_url(&self) -> Option<String> {
        crate::qr::dashboard_url(self.upload.key())
    }

    /// Open the web dashboard in the default browser, already signed in.
    pub fn open_web_dashboard(&self) -> Result<(), String> {
        let url = self
            .web_dashboard_url()
            .ok_or_else(|| "No account key yet".to_string())?;
        open::that(&url).map_err(|err| err.to_string())
    }

    /// Stop the tracker and sync worker, giving them a moment to flush.
    pub fn shutdown(&self, wait: Duration) {
        self.stop.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + wait;
        while Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        let _ = self.sync.flush(Duration::from_secs(2));
        let _ = self.upload.flush(Duration::from_secs(2));
    }
}
