use crate::commands::settings_commands::{
    load_persisted_config, load_recent_jobs_count, RuntimeReadiness,
};
use crate::message::{Message, Route};
use crate::screens::{main_tab, settings_tab};
use crate::state::{MainState, PreviewState};
use iced::widget::{button, column, row, text_editor, Space};
use iced::{executor, Application, Command, Element, Length, Subscription, Theme};
use pdf_agent_core::pipeline::job_event::JobEvent;
use pdf_agent_core::runtime::JobManager;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedReceiver;

pub struct App {
    pub route: Route,
    pub main_state: MainState,
    pub feedback_input: String,
    pub job_manager: Arc<JobManager>,
    pub current_job_id: Option<String>,
    pub current_file_path: Option<PathBuf>,
    pub event_receiver: Arc<tokio::sync::Mutex<Option<UnboundedReceiver<JobEvent>>>>,
    pub current_page_index: usize,
    pub total_pages: usize,
    pub rendered_page_image: Option<pdf_agent_core::providers::traits::PageImage>,
    /// Pre-composited PDF preview handle with low-confidence & selected block overlays,
    /// rebuilt only on page/selection/document changes instead of every UI frame.
    pub cached_pdf_handle: Option<iced::widget::image::Handle>,
    pub is_loading_image: bool,
    pub image_error: Option<String>,
    pub selected_block_id: Option<String>,
    pub block_editor: text_editor::Content,
    pub diff_mode: bool,
    pub patch_preview: Option<String>,
    pub history: Vec<(pdf_agent_core::schema::document::Document, String)>,
    pub history_index: usize,
    pub config: pdf_agent_core::config::PipelineConfig,
    pub api_key: String,
    pub preview: PreviewState,
    pub runtime_readiness: RuntimeReadiness,
}

impl Application for App {
    type Executor = executor::Default;
    type Message = Message;
    type Theme = Theme;
    type Flags = ();

    fn new(_flags: Self::Flags) -> (Self, Command<Self::Message>) {
        let config = load_persisted_config();
        let runtime_readiness = RuntimeReadiness::probe(&config);
        let api_key = pdf_agent_storage::KeyringStore::new()
            .get_api_key(&config.llm.provider)
            .unwrap_or_default();
        let mut preview = PreviewState::default();
        if let Ok(db) = pdf_agent_storage::DbConnection::open_default() {
            let today = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| format!("day_{}", d.as_secs() / 86400))
                .unwrap_or_else(|_| "today".to_string());
            preview.tokens_used_today = db.get_tokens_used(&today).unwrap_or(0);
        }
        preview.recent_jobs_count = load_recent_jobs_count();

        (
            Self {
                route: Route::Main,
                main_state: MainState::Empty,
                feedback_input: String::new(),
                job_manager: Arc::new(JobManager::new()),
                current_job_id: None,
                current_file_path: None,
                event_receiver: Arc::new(tokio::sync::Mutex::new(None)),
                current_page_index: 0,
                total_pages: 0,
                rendered_page_image: None,
                cached_pdf_handle: None,
                is_loading_image: false,
                image_error: None,
                selected_block_id: None,
                block_editor: text_editor::Content::new(),
                diff_mode: false,
                patch_preview: None,
                history: Vec::new(),
                history_index: 0,
                config,
                api_key,
                preview,
                runtime_readiness,
            },
            Command::none(),
        )
    }

    fn title(&self) -> String {
        // Dynamic title per ui-interaction-spec §2.1
        if let Some(ref path) = self.current_file_path {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            format!("PPT_Agent_Rust — {}", name)
        } else {
            "PPT_Agent_Rust - PDF to Markdown Converter".to_string()
        }
    }

    fn update(&mut self, message: Self::Message) -> Command<Self::Message> {
        crate::update_handler::handle_message(self, message)
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let nav = row![
            button("Workspace").on_press(Message::TabChanged(Route::Main)),
            Space::with_width(10),
            button("Settings").on_press(Message::TabChanged(Route::Settings)),
        ]
        .padding(10)
        .width(Length::Fill);

        let content: Element<'_, Self::Message> = match self.route {
            Route::Main => main_tab::view(
                &self.main_state,
                &self.feedback_input,
                self.current_page_index,
                self.total_pages,
                self.cached_pdf_handle.as_ref(),
                self.is_loading_image,
                self.image_error.as_deref(),
                self.selected_block_id.as_deref(),
                &self.block_editor,
                self.diff_mode,
                self.patch_preview.as_deref(),
                self.history_index,
                self.history.len(),
                &self.config,
                &self.preview,
            ),
            Route::Settings => settings_tab::view(
                &self.config,
                &self.api_key,
                &self.runtime_readiness,
                self.preview.settings_status.as_deref(),
                self.preview.recent_jobs_count,
            ),
        };

        column![nav, content].into()
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        let rx_mutex = self.event_receiver.clone();
        let job_sub =
            Subscription::from_recipe(crate::subscriptions::job_events::JobEventsRecipe { rx_mutex });
        let drop_sub = iced::event::listen_with(|event, _status| match event {
            iced::Event::Window(_, iced::window::Event::FileDropped(path)) => {
                Some(Message::FileDropped(path))
            }
            _ => None,
        });
        Subscription::batch(vec![job_sub, drop_sub])
    }
}
