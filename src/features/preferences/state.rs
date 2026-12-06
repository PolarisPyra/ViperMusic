pub(crate) struct PreferencesState {
    pub(crate) category: Option<super::screen::Category>,
    /// Preview textures for the app logo picker, filled the first time it is shown.
    pub(crate) logo_thumbnails: Vec<std::sync::Arc<gpui::RenderImage>>,
    /// Where updating stands, refreshed each frame for the About page.
    pub(crate) update_state: crate::platform::updates::UpdateState,
    pub(crate) lastfm_api_key_draft: String,
    pub(crate) lastfm_api_secret_draft: String,
    pub(crate) smb_url_draft: String,
    pub(crate) smb_username: String,
    pub(crate) smb_password: String,
    pub(crate) smb_workgroup: String,
}

impl PreferencesState {
    pub(crate) fn new(lastfm_api_key_draft: String, lastfm_api_secret_draft: String) -> Self {
        Self {
            category: None,
            logo_thumbnails: Vec::new(),
            update_state: crate::platform::updates::UpdateState::Idle,
            lastfm_api_key_draft,
            lastfm_api_secret_draft,
            smb_url_draft: String::new(),
            smb_username: String::new(),
            smb_password: String::new(),
            smb_workgroup: String::new(),
        }
    }
}
