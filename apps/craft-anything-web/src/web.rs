//! The browser shell: eframe web runner, local file picker, navigation and backend discovery.

use crate::viewer::{Inbox, Viewer};
use std::sync::{Arc, Mutex};
use wasm_bindgen::JsCast as _;

const CANVAS_ID: &str = "craft_anything_canvas";
const LOADING_ID: &str = "craft_anything_loading";

type BackendStatus = Arc<Mutex<Option<Result<String, String>>>>;
type ProjectsStatus = Arc<Mutex<Option<Result<Vec<crate::api::Project>, String>>>>;

pub fn start() {
    eframe::WebLogger::init(log::LevelFilter::Info).ok();
    wasm_bindgen_futures::spawn_local(async {
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            log::error!("no document");
            return;
        };
        let Some(canvas) = document.get_element_by_id(CANVAS_ID).and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok()) else {
            log::error!("missing <canvas id=\"{CANVAS_ID}\">");
            return;
        };
        let mut options = eframe::WebOptions::default();
        // `?webgl`: force the WebGL2 backend instead of WebGPU.
        if query().contains("webgl")
            && let eframe::egui_wgpu::WgpuSetup::CreateNew(create) = &mut options.wgpu_options.wgpu_setup
        {
            create.instance_descriptor.backends = eframe::wgpu::Backends::GL;
        }
        let result = eframe::WebRunner::new()
            .start(
                canvas,
                options,
                Box::new(|cc| {
                    if let Some(rs) = &cc.wgpu_render_state {
                        log::info!("craft-anything-web: wgpu backend {:?}", rs.adapter.get_info().backend);
                    }
                    Viewer::setup(&cc.egui_ctx);
                    let inbox = Inbox::default();
                    let open = open_picker(inbox.clone(), cc.egui_ctx.clone());
                    let read_drop = read_dropped(inbox.clone(), cc.egui_ctx.clone());

                    let backend_status: BackendStatus = Arc::new(Mutex::new(None));
                    Ok(Box::new(Shell {
                        viewer: Viewer::new(inbox, open, read_drop),
                        page: Page::Home,
                        backend_status,
                        api_base: "http://127.0.0.1:8787".to_string(),
                        api_token: String::new(),
                        projects_status: Arc::new(Mutex::new(None)),
                        project_name: String::new(),
                        project_description: String::new(),
                        editing_project_id: None,
                        editing_project_name: String::new(),
                        editing_project_description: String::new(),
                        pending_delete_project_id: None,
                    }))
                }),
            )
            .await;
        if let Some(el) = document.get_element_by_id(LOADING_ID) {
            match result {
                Ok(()) => el.remove(),
                Err(e) => el.set_inner_html(&format!("<p>Craft Anything failed to start: {e:?}</p><p>A browser with WebGPU or WebGL2 is required.</p>")),
            }
        }
    });
}

/// The Open button: the browser's file picker, read into memory, then handed to the next frame.
fn open_picker(inbox: Inbox, ctx: egui::Context) -> Box<dyn Fn()> {
    Box::new(move || {
        let inbox = inbox.clone();
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let Some(file) = rfd::AsyncFileDialog::new().pick_file().await else { return };
            let bytes = file.read().await;
            deliver(&inbox, &ctx, Ok((file.file_name(), bytes)));
        });
    })
}

/// A dropped file: browsers only read file contents asynchronously.
fn read_dropped(inbox: Inbox, ctx: egui::Context) -> Box<dyn Fn(egui::DroppedFileHandle)> {
    Box::new(move |file| {
        let inbox = inbox.clone();
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let name = file.path().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "the file".to_string());
            let got = file.bytes_async().await.map(|b| (name.clone(), b)).map_err(|e| format!("The browser couldn't read {name}: {e}"));
            deliver(&inbox, &ctx, got);
        });
    })
}

fn deliver(inbox: &Inbox, ctx: &egui::Context, got: Result<(String, Vec<u8>), String>) {
    if let Ok(mut slot) = inbox.lock() {
        *slot = Some(got);
    }
    ctx.request_repaint();
}

fn query() -> String {
    web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Analyze,
    Projects,
    Build,
    Check,
    Agent,
    Settings,
}

impl Page {
    const ALL: [(Self, &'static str); 7] = [
        (Self::Home, "Home"),
        (Self::Analyze, "Analyze"),
        (Self::Projects, "Projects"),
        (Self::Build, "Build"),
        (Self::Check, "Check"),
        (Self::Agent, "AI Agent"),
        (Self::Settings, "Settings"),
    ];

    fn heading(self) -> &'static str {
        match self {
            Self::Home => "Craft Anything Web Edition",
            Self::Analyze => "Local file analysis",
            Self::Projects => "Projects",
            Self::Build => "Build",
            Self::Check => "Check & validation",
            Self::Agent => "AI Agent",
            Self::Settings => "Settings",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Home => "Browser-first workspace. Local analysis runs in this page; host-bound features connect through a secured backend.",
            Self::Analyze => "Choose a file or drop it into the analysis view. Current local triage runs in the browser.",
            Self::Projects => "Create, list, edit and delete project metadata through the authenticated backend API.",
            Self::Build => "Build and rebuild operations require an isolated backend worker and explicit approval. No build is executed by this placeholder.",
            Self::Check => "Validation jobs and external tool checks require backend workers. No check is reported as passed until a real handler returns its result.",
            Self::Agent => "AI provider credentials and tool execution belong on the secured backend. No provider is connected in this shell.",
            Self::Settings => "Configure the local backend connection. The bearer token is kept only in this page session.",
        }
    }

    fn availability(self) -> &'static str {
        match self {
            Self::Analyze => "AVAILABLE — browser-local file triage",
            Self::Projects => "IMPLEMENTED — authenticated backend API required",
            Self::Settings => "IMPLEMENTED — session-only backend connection settings",
            Self::Home => "FOUNDATION — navigation shell",
            _ => "NOT CONNECTED — backend/API implementation required",
        }
    }
}

struct Shell {
    viewer: Viewer,
    page: Page,
    backend_status: BackendStatus,
    api_base: String,
    api_token: String,
    projects_status: ProjectsStatus,
    project_name: String,
    project_description: String,
    editing_project_id: Option<String>,
    editing_project_name: String,
    editing_project_description: String,
    pending_delete_project_id: Option<String>,
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::TopBottomPanel::top("web_edition_navigation").show(&ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("CRAFT ANYTHING").strong().size(15.0));
                ui.separator();
                for (page, label) in Page::ALL {
                    if ui.selectable_label(self.page == page, label).clicked() {
                        self.page = page;
                    }
                }
            });
        });

        if self.page == Page::Analyze {
            self.viewer.ui(ui);
            return;
        }

        egui::CentralPanel::default().show(&ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(28.0);
                ui.heading(self.page.heading());
                ui.add_space(8.0);
                ui.label(self.page.description());
                ui.add_space(16.0);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(egui::RichText::new(self.page.availability()).strong());
                    if self.page == Page::Home {
                        ui.add_space(8.0);
                        ui.label("Start with Analyze to run the currently implemented browser-local feature.");
                        if ui.button("Open local analysis").clicked() {
                            self.page = Page::Analyze;
                        }
                        ui.add_space(12.0);
                        render_backend_status(ui, &self.backend_status);
                    } else if self.page == Page::Settings {
                        ui.add_space(8.0);
                        ui.label("Backend API connection (token remains in memory for this page session only):");
                        ui.label("API base URL");
                        ui.add(egui::TextEdit::singleline(&mut self.api_base).desired_width(f32::INFINITY));
                        ui.label("Bearer token");
                        ui.add(egui::TextEdit::singleline(&mut self.api_token).password(true).desired_width(f32::INFINITY));
                        ui.add_space(8.0);
                        if ui.button("Connect / refresh capabilities").clicked() {
                            let base = self.api_base.clone();
                            let token = self.api_token.clone();
                            let status = self.backend_status.clone();
                            let repaint = ctx.clone();
                            wasm_bindgen_futures::spawn_local(async move {
                                let result = crate::api::fetch_capabilities(&base, &token).await;
                                if let Ok(mut slot) = status.lock() { *slot = Some(result); }
                                repaint.request_repaint();
                            });
                        }
                        render_backend_status(ui, &self.backend_status);
                    } else if self.page == Page::Projects {
                        ui.add_space(8.0);
                        ui.label("Projects are loaded from the authenticated backend and persist in its project store.");
                        ui.horizontal(|ui| {
                            if ui.button("Load / refresh projects").clicked() {
                                load_projects(self.api_base.clone(), self.api_token.clone(), self.projects_status.clone(), ctx.clone());
                            }
                        });
                        ui.separator();
                        ui.label("Create project");
                        ui.label("Name");
                        ui.add(egui::TextEdit::singleline(&mut self.project_name).desired_width(f32::INFINITY));
                        ui.label("Description");
                        ui.add(egui::TextEdit::singleline(&mut self.project_description).desired_width(f32::INFINITY));
                        if ui.button("Create project").clicked() {
                            let name = self.project_name.trim().to_string();
                            let description = self.project_description.trim().to_string();
                            if name.is_empty() {
                                if let Ok(mut slot) = self.projects_status.lock() { *slot = Some(Err("Project name cannot be empty.".to_string())); }
                            } else {
                                let base = self.api_base.clone();
                                let token = self.api_token.clone();
                                let state = self.projects_status.clone();
                                let repaint = ctx.clone();
                                wasm_bindgen_futures::spawn_local(async move {
                                    let result = crate::api::create_project(&base, &token, &name, &description).await;
                                    let listing = match result {
                                        Ok(_created) => crate::api::fetch_projects(&base, &token).await,
                                        Err(error) => Err(error),
                                    };
                                    if let Ok(mut slot) = state.lock() { *slot = Some(listing); }
                                    repaint.request_repaint();
                                });
                                self.project_name.clear();
                                self.project_description.clear();
                            }
                        }
                        if let Some(edit_id) = self.editing_project_id.clone() {
                            ui.separator();
                            ui.heading("Edit selected project");
                            ui.label(format!("Project ID: {edit_id}"));
                            ui.label("Name");
                            ui.add(egui::TextEdit::singleline(&mut self.editing_project_name).desired_width(f32::INFINITY));
                            ui.label("Description");
                            ui.add(egui::TextEdit::singleline(&mut self.editing_project_description).desired_width(f32::INFINITY));
                            if ui.button("Save project changes").clicked() {
                                let id = edit_id;
                                let name = self.editing_project_name.trim().to_string();
                                let description = self.editing_project_description.trim().to_string();
                                let base = self.api_base.clone();
                                let token = self.api_token.clone();
                                let state = self.projects_status.clone();
                                let repaint = ctx.clone();
                                let current = self.projects_status.lock().ok().and_then(|guard| guard.clone()).and_then(Result::ok)
                                    .and_then(|list| list.into_iter().find(|project| project.id == id));
                                if let Some(project) = current {
                                    wasm_bindgen_futures::spawn_local(async move {
                                        let result = crate::api::update_project(&base, &token, &id, project.revision, &name, &description).await;
                                        let listing = match result {
                                            Ok(_updated) => crate::api::fetch_projects(&base, &token).await,
                                            Err(error) => Err(error),
                                        };
                                        if let Ok(mut slot) = state.lock() { *slot = Some(listing); }
                                        repaint.request_repaint();
                                    });
                                    self.editing_project_id = None;
                                } else if let Ok(mut slot) = self.projects_status.lock() {
                                    *slot = Some(Err("The selected project is not in the current loaded list; refresh first.".to_string()));
                                }
                            }
                        }
                        render_projects(ui, &self.projects_status, &self.api_base, &self.api_token, ctx.clone(),
                            &mut self.editing_project_id, &mut self.editing_project_name, &mut self.editing_project_description,
                            &mut self.pending_delete_project_id);
                    } else {
                        ui.add_space(8.0);
                        ui.label("This screen is intentionally marked unavailable until its real API handler and verification tests are implemented.");
                    }
                });
                ui.add_space(12.0);
                ui.label(egui::RichText::new("No placeholder action executes a system operation or claims a successful result.").small().weak());
            });
        });
    }
}

fn render_backend_status(ui: &mut egui::Ui, status: &BackendStatus) {
    ui.separator();
    ui.label(egui::RichText::new("Backend capability discovery").strong());
    match status.lock() {
        Ok(state) => match state.as_ref() {
            None => {
                ui.label("Not connected — open Settings to connect to the backend.");
            }
            Some(Ok(json)) => {
                ui.label(egui::RichText::new("Connected — capability response validated").color(egui::Color32::from_rgb(0x3f, 0xb2, 0x7f)));
                egui::CollapsingHeader::new("Capability payload").show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(json).monospace().size(12.0)).wrap());
                });
            }
            Some(Err(error)) => {
                ui.label(egui::RichText::new("Backend not reachable or response invalid").color(egui::Color32::from_rgb(0xe0, 0xa2, 0x3a)));
                ui.label(error);
            }
        },
        Err(_) => {
            ui.label("Backend status is unavailable because its state lock failed.");
        }
    }
}

fn load_projects(base: String, token: String, state: ProjectsStatus, ctx: egui::Context) {
    wasm_bindgen_futures::spawn_local(async move {
        let result = crate::api::fetch_projects(&base, &token).await;
        if let Ok(mut slot) = state.lock() { *slot = Some(result); }
        ctx.request_repaint();
    });
}

fn render_projects(ui: &mut egui::Ui, state: &ProjectsStatus, base: &str, token: &str, ctx: egui::Context,
    editing_id: &mut Option<String>, editing_name: &mut String, editing_description: &mut String,
    pending_delete_id: &mut Option<String>) {
    ui.separator();
    ui.heading("Saved projects");
    let snapshot = match state.lock() {
        Ok(guard) => guard.clone(),
        Err(_) => {
            ui.label("Project state lock failed.");
            return;
        }
    };
    match snapshot {
        None => {
            ui.label("Projects have not been loaded yet. Use Load / refresh projects.");
        }
        Some(Err(error)) => {
            ui.label(egui::RichText::new(format!("Project API error: {error}")).color(egui::Color32::from_rgb(0xe0, 0xa2, 0x3a)));
        }
        Some(Ok(projects)) if projects.is_empty() => {
            ui.label("No saved projects yet.");
        }
        Some(Ok(projects)) => {
            ui.label(format!("{} project(s)", projects.len()));
            for project in projects {
                ui.group(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(&project.name).strong());
                        ui.label(format!("revision {}", project.revision));
                        if ui.button("Edit").clicked() {
                            *editing_id = Some(project.id.clone());
                            *editing_name = project.name.clone();
                            *editing_description = project.description.clone();
                        }
                        if ui.button("Delete").clicked() {
                            *pending_delete_id = Some(project.id.clone());
                        }
                    });
                    if pending_delete_id.as_deref() == Some(project.id.as_str()) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Delete this project permanently?");
                            if ui.button("Confirm delete").clicked() {
                                if editing_id.as_deref() == Some(project.id.as_str()) {
                                    *editing_id = None;
                                }
                                *pending_delete_id = None;
                                let base = base.to_string();
                                let token = token.to_string();
                                let state = state.clone();
                                let ctx = ctx.clone();
                                let id = project.id.clone();
                                wasm_bindgen_futures::spawn_local(async move {
                                    let result = crate::api::delete_project(&base, &token, &id).await;
                                    let listing = match result {
                                        Ok(()) => crate::api::fetch_projects(&base, &token).await,
                                        Err(error) => Err(error),
                                    };
                                    if let Ok(mut slot) = state.lock() { *slot = Some(listing); }
                                    ctx.request_repaint();
                                });
                            }
                            if ui.button("Cancel").clicked() {
                                *pending_delete_id = None;
                            }
                        });
                    }
                    if !project.description.is_empty() {
                        ui.label(&project.description);
                    }
                    ui.label(egui::RichText::new(format!("ID: {} | created: {} | updated: {}", project.id, project.created_at, project.updated_at)).small().weak());
                });
            }
        }
    }
}
