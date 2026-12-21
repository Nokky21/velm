use super::*;

impl ClientShellState {
    pub(super) fn record_binding(
        &mut self,
        binding: crate::input::KeybindMatch,
        outcome: &mut ClientShellInput,
    ) {
        match binding {
            crate::input::KeybindMatch::Action(crate::input::KeybindAction::Detach) => {
                outcome.detach = true;
            }
            crate::input::KeybindMatch::Action(crate::input::KeybindAction::ToggleSidebar) => {
                self.sidebar_collapsed = !self.sidebar_collapsed;
                self.sidebar_collapsed_manual = true;
                self.reveal_navigation_workspace = true;
                self.invalidate_pane_surface();
                outcome.repaint = true;
                outcome.resize = true;
                self.persist_chrome_preferences(outcome);
            }
            crate::input::KeybindMatch::Action(action) => {
                if self.workspace_preview_action_blocked()
                    && matches!(
                        action,
                        crate::input::KeybindAction::RenameWorkspace
                            | crate::input::KeybindAction::CloseWorkspace
                    )
                {
                    self.receive_endpoint_unavailable(
                        "Select an available workspace and press Enter before renaming or closing it"
                            .into(),
                    );
                    outcome.repaint = true;
                    return;
                }
                if matches!(
                    action,
                    crate::input::KeybindAction::NewWorktree
                        | crate::input::KeybindAction::OpenWorktree
                        | crate::input::KeybindAction::RemoveWorktree
                ) {
                    self.begin_worktree_action(action, outcome);
                    return;
                }
                if action == crate::input::KeybindAction::OpenNavigator {
                    self.open_navigator_overlay();
                    outcome.repaint = true;
                    return;
                }
                if action == crate::input::KeybindAction::Help {
                    self.overlay = Some(ClientShellOverlay::Help(ClientHelpOverlay {
                        query: TextEditor::default(),
                        search_focused: false,
                        scroll: 0,
                    }));
                    outcome.repaint = true;
                    return;
                }
                if action == crate::input::KeybindAction::Settings {
                    self.open_settings_overlay();
                    outcome.repaint = true;
                    return;
                }
                if action == crate::input::KeybindAction::OpenNotificationTarget {
                    self.focus_visible_notification(outcome);
                    return;
                }
                if action == crate::input::KeybindAction::ReloadConfig {
                    self.push_endpoint_method_with_kind(
                        crate::api::schema::Method::ServerReloadConfig(
                            crate::api::schema::EmptyParams::default(),
                        ),
                        PendingEndpointKind::ReloadConfig,
                        outcome,
                    );
                    self.reload_client_config();
                    self.invalidate_pane_surface();
                    outcome.repaint = true;
                    outcome.resize = true;
                    return;
                }
                if action == crate::input::KeybindAction::NewWorkspace {
                    if self.config.prompt_new_workspace_name {
                        self.open_new_workspace_overlay();
                    } else {
                        self.push_endpoint_method(
                            crate::api::schema::Method::WorkspaceCreate(
                                crate::api::schema::WorkspaceCreateParams {
                                    source_workspace_id: self.workspace_action_id(),
                                    cwd: None,
                                    focus: true,
                                    label: None,
                                    env: Default::default(),
                                },
                            ),
                            outcome,
                        );
                    }
                    outcome.repaint = true;
                    return;
                }
                if action == crate::input::KeybindAction::RenameWorkspace {
                    self.open_rename_workspace_overlay();
                    outcome.repaint = true;
                    return;
                }
                if action == crate::input::KeybindAction::CloseWorkspace {
                    if let Some(workspace_id) = self.workspace_action_id() {
                        self.request_workspace_close(workspace_id, None, outcome);
                    }
                    outcome.repaint = true;
                    return;
                }
                if action == crate::input::KeybindAction::ClosePane {
                    if let Some(pane_id) = self
                        .snapshot
                        .as_deref()
                        .and_then(|snapshot| snapshot.focused_pane_id.clone())
                    {
                        self.request_pane_close(pane_id, outcome);
                    }
                    return;
                }
                if action == crate::input::KeybindAction::CloseTab {
                    if let Some(tab_id) = self
                        .snapshot
                        .as_deref()
                        .and_then(|snapshot| snapshot.focused_tab_id.clone())
                    {
                        self.request_tab_close(tab_id, outcome);
                    }
                    return;
                }
                if action == crate::input::KeybindAction::NewTab && self.config.prompt_new_tab_name
                {
                    self.open_new_tab_overlay();
                    outcome.repaint = true;
                    return;
                }
                if action == crate::input::KeybindAction::RenameTab {
                    self.open_rename_tab_overlay();
                    outcome.repaint = true;
                    return;
                }
                if action == crate::input::KeybindAction::RenamePane {
                    self.open_rename_pane_overlay();
                    outcome.repaint = true;
                    return;
                }
                if action == crate::input::KeybindAction::WorkspacePicker {
                    self.pending_workspace_highlight = None;
                    self.mobile_switcher_scroll = 0;
                    self.reveal_mobile_workspace = false;
                    self.mode = ClientShellMode::Navigate;
                    self.navigate_workspace_id = self.focused_navigation_target();
                    self.reveal_navigation_workspace = true;
                    outcome.repaint = true;
                    return;
                }
                if action == crate::input::KeybindAction::EnterResizeMode {
                    self.mode = ClientShellMode::Resize;
                    outcome.repaint = true;
                    return;
                }
                if action == crate::input::KeybindAction::CopyMode {
                    if self.enter_copy_mode(outcome) {
                        outcome.repaint = true;
                    }
                    return;
                }
                if self.handle_endpoint_navigation(action, outcome) {
                    return;
                }
                if let Some(method) = self.endpoint_method_for_action(action) {
                    self.push_endpoint_method(method, outcome);
                    return;
                }
                outcome.actions.push(ClientShellAction::Keybind(action));
            }
            crate::input::KeybindMatch::Command(command) => {
                let action = command.action.into();
                let resolved_labels = command.bindings.labels();
                let command_id = self.snapshot.as_deref().and_then(|snapshot| {
                    if let Some(candidate) = snapshot.commands.iter().find(|candidate| {
                        candidate.command_id == command.command && candidate.action == action
                    }) {
                        return Some(candidate.command_id.clone());
                    }
                    let mut candidates = snapshot.commands.iter().filter(|candidate| {
                        candidate.action == action
                            && !resolved_labels.is_empty()
                            && resolved_labels
                                .iter()
                                .all(|label| candidate.binding_labels.contains(label))
                    });
                    let candidate = candidates.next()?;
                    candidates
                        .next()
                        .is_none()
                        .then(|| candidate.command_id.clone())
                });
                let Some(command_id) = command_id else {
                    self.set_endpoint_error(
                        "custom command is not available on this endpoint; reload configuration",
                    );
                    outcome.repaint = true;
                    return;
                };
                let Some(snapshot) = self.snapshot.as_deref() else {
                    return;
                };
                let selection = (action == crate::protocol::ClientShellCommandAction::PluginAction)
                    .then(|| {
                        let selection = self.selection.as_ref()?;
                        if !selection.is_visible() {
                            return None;
                        }
                        if snapshot.focused_pane_id.as_deref() != Some(selection.pane_id.as_str()) {
                            return None;
                        }
                        let content_revision = self
                            .pane_surface
                            .as_ref()?
                            .panes
                            .iter()
                            .find(|pane| pane.pane_id == selection.pane_id)?
                            .content_revision;
                        let (anchor, cursor) = selection.ordered_cells();
                        Some(crate::api::schema::PaneSelectionReadParams {
                            pane_id: selection.pane_id.clone(),
                            anchor: crate::api::schema::PaneTextPoint {
                                row: anchor.0,
                                col: anchor.1,
                            },
                            cursor: crate::api::schema::PaneTextPoint {
                                row: cursor.0,
                                col: cursor.1,
                            },
                            content_revision: Some(content_revision),
                        })
                    })
                    .flatten();
                let params = crate::api::schema::CommandInvokeParams {
                    command_id,
                    workspace_id: snapshot.focused_workspace_id.clone(),
                    tab_id: snapshot.focused_tab_id.clone(),
                    pane_id: snapshot.focused_pane_id.clone(),
                    selection,
                };
                if action == crate::protocol::ClientShellCommandAction::Popup {
                    self.popup_pending = true;
                    self.popup_pending_deadline = None;
                    if !self.push_endpoint_method_with_kind(
                        crate::api::schema::Method::CommandInvoke(params),
                        PendingEndpointKind::PopupCommand,
                        outcome,
                    ) {
                        self.popup_pending = false;
                    }
                } else {
                    self.push_endpoint_method(
                        crate::api::schema::Method::CommandInvoke(params),
                        outcome,
                    );
                }
            }
        }
    }

    pub(super) fn request_selection_copy(&mut self, outcome: &mut ClientShellInput, live: bool) {
        let Some(selection) = self.selection.as_ref() else {
            return;
        };
        let pane_id = selection.pane_id.clone();
        let content_revision = self
            .pane_surface
            .as_ref()
            .and_then(|surface| surface.panes.iter().find(|pane| pane.pane_id == pane_id))
            .map(|pane| pane.content_revision)
            // Read an explicit selection atomically from the live terminal. Output
            // between the displayed frame and this request must not reject the copy.
            .filter(|_| !live);
        let (anchor, cursor) = selection.ordered_cells();
        self.push_endpoint_method_with_kind(
            crate::api::schema::Method::PaneSelectionRead(
                crate::api::schema::PaneSelectionReadParams {
                    pane_id,
                    anchor: crate::api::schema::PaneTextPoint {
                        row: anchor.0,
                        col: anchor.1,
                    },
                    cursor: crate::api::schema::PaneTextPoint {
                        row: cursor.0,
                        col: cursor.1,
                    },
                    content_revision,
                },
            ),
            PendingEndpointKind::SelectionCopy,
            outcome,
        );
    }

    pub(super) fn push_endpoint_method(
        &mut self,
        method: crate::api::schema::Method,
        outcome: &mut ClientShellInput,
    ) {
        self.push_endpoint_method_with_kind(method, PendingEndpointKind::Generic, outcome);
    }

    pub(super) fn push_endpoint_notice(
        &mut self,
        kind: ClientEndpointNoticeKind,
        code: impl Into<String>,
        title: impl Into<String>,
        body: impl Into<String>,
    ) -> bool {
        let key = ClientEndpointNoticeKey {
            boot_id: self
                .snapshot
                .as_deref()
                .map(|snapshot| snapshot.boot_id.clone())
                .unwrap_or_else(|| "disconnected".to_owned()),
            kind,
            code: code.into(),
        };
        let body = body.into();
        if kind == ClientEndpointNoticeKind::Rejected {
            if self
                .visible_endpoint_notice
                .as_ref()
                .is_some_and(|notice| notice.key == key && notice.body == body)
            {
                return false;
            }
        } else if !self.endpoint_notice_seen.insert(key.clone()) {
            return false;
        }
        let duration_seconds = if kind == ClientEndpointNoticeKind::Rejected {
            3
        } else {
            8
        };
        self.visible_endpoint_notice = Some(ClientVisibleEndpointNotice {
            key,
            title: title.into(),
            body,
            deadline: std::time::Instant::now() + std::time::Duration::from_secs(duration_seconds),
        });
        true
    }

    pub(super) fn push_endpoint_method_with_kind(
        &mut self,
        method: crate::api::schema::Method,
        kind: PendingEndpointKind,
        outcome: &mut ClientShellInput,
    ) -> bool {
        let changes_focus = match &method {
            crate::api::schema::Method::WorkspaceFocus(_)
            | crate::api::schema::Method::TabFocus(_)
            | crate::api::schema::Method::PaneFocus(_)
            | crate::api::schema::Method::PaneFocusDirection(_) => true,
            crate::api::schema::Method::WorkspaceCreate(params) => params.focus,
            crate::api::schema::Method::TabCreate(params) => params.focus,
            crate::api::schema::Method::PaneSplit(params) => params.focus,
            _ => false,
        };
        if changes_focus {
            outcome.repaint |= self.pending_workspace_highlight.take().is_some();
        }
        if !self.endpoint_is_online(&self.active_endpoint_id) {
            let label = self.active_endpoint_label().to_owned();
            outcome.repaint |= self.receive_endpoint_unavailable(format!("{label} is not ready"));
            return false;
        }
        let method_name = crate::api::api_method_name(&method).to_owned();
        if !self.supports_endpoint_method(&method) {
            outcome.repaint |= self.push_endpoint_notice(
                ClientEndpointNoticeKind::Unsupported,
                method_name.clone(),
                "Action unavailable",
                format!(
                    "This server does not support {method_name} yet. Update and restart it to enable this action."
                ),
            );
            return false;
        }
        let Some(snapshot) = self.snapshot.as_deref() else {
            return false;
        };
        let confirmation_workspace_id = match &method {
            crate::api::schema::Method::TabClose(target) => snapshot
                .tabs
                .iter()
                .find(|tab| tab.tab_id == target.tab_id)
                .map(|tab| tab.workspace_id.clone()),
            crate::api::schema::Method::PaneClose(target) => snapshot
                .panes
                .iter()
                .find(|pane| pane.pane_id == target.pane_id)
                .map(|pane| pane.workspace_id.clone()),
            _ => None,
        };
        let request_id = self.next_request_id;
        self.next_request_id = self.next_request_id.saturating_add(1);
        let request_id = format!("client-shell:{request_id}");
        self.pending_requests.insert(
            request_id.clone(),
            PendingEndpointRequest {
                boot_id: snapshot.boot_id.clone(),
                method_name,
                confirmation_workspace_id,
                kind,
            },
        );
        outcome.actions.push(ClientShellAction::Endpoint {
            endpoint_id: self.active_endpoint_id.clone(),
            boot_id: snapshot.boot_id.clone(),
            request: Box::new(crate::api::schema::Request {
                id: request_id,
                method,
            }),
        });
        true
    }

    pub(crate) fn receive_endpoint_error(&mut self, message: String) -> bool {
        self.push_endpoint_notice(
            ClientEndpointNoticeKind::Rejected,
            "paste_rejected",
            "Paste rejected",
            message,
        )
    }

    pub(crate) fn receive_endpoint_unavailable(&mut self, message: String) -> bool {
        self.push_endpoint_notice(
            ClientEndpointNoticeKind::Unavailable,
            message.clone(),
            "Endpoint unavailable",
            message,
        )
    }

    pub(crate) fn focus_endpoint_target(
        &mut self,
        target: ClientEndpointFocusTarget,
    ) -> Vec<ClientShellAction> {
        #[cfg(windows)]
        if !self.notification_target_is_current(&self.active_endpoint_id, &target) {
            return Vec::new();
        }
        let method = match target {
            ClientEndpointFocusTarget::Workspace(workspace_id) => {
                crate::api::schema::Method::WorkspaceFocus(crate::api::schema::WorkspaceTarget {
                    workspace_id,
                })
            }
            ClientEndpointFocusTarget::Tab(tab_id) => {
                crate::api::schema::Method::TabFocus(crate::api::schema::TabTarget { tab_id })
            }
            ClientEndpointFocusTarget::Pane(pane_id) => {
                crate::api::schema::Method::PaneFocus(crate::api::schema::PaneTarget { pane_id })
            }
            #[cfg(windows)]
            ClientEndpointFocusTarget::Notification { pane_id, .. } => {
                crate::api::schema::Method::PaneFocus(crate::api::schema::PaneTarget { pane_id })
            }
        };
        let mut outcome = ClientShellInput::default();
        self.push_endpoint_method(method, &mut outcome);
        outcome.actions
    }

    pub(crate) fn cancel_endpoint_request(&mut self, request_id: &str) -> bool {
        let Some(pending) = self.pending_requests.get(request_id) else {
            return false;
        };
        let boot_id = pending.boot_id.clone();
        let (repaint, actions) = self.handle_endpoint_result(
            &boot_id,
            request_id,
            Err(ClientShellEndpointError {
                code: Some("endpoint_cancelled".into()),
                message: "This server action was interrupted. Check its state before retrying."
                    .into(),
            }),
        );
        debug_assert!(
            actions.is_empty(),
            "cancellation must not start another action"
        );
        repaint
    }

    pub(crate) fn handle_endpoint_result(
        &mut self,
        boot_id: &str,
        request_id: &str,
        result: Result<crate::api::schema::ResponseResult, ClientShellEndpointError>,
    ) -> (bool, Vec<ClientShellAction>) {
        let Some(pending) = self.pending_requests.remove(request_id) else {
            return (false, Vec::new());
        };
        if pending.boot_id != boot_id
            || self
                .snapshot
                .as_deref()
                .is_none_or(|snapshot| snapshot.boot_id != boot_id)
        {
            return (false, Vec::new());
        }
        if let PendingEndpointKind::PaneLinkResolve { target } = pending.kind {
            return self.complete_link_hover(target, result);
        }
        if result.is_ok() {
            let timeout_key = ClientEndpointNoticeKey {
                boot_id: boot_id.to_owned(),
                kind: ClientEndpointNoticeKind::Timeout,
                code: pending.method_name.clone(),
            };
            self.endpoint_notice_seen.remove(&timeout_key);
        }
        if let Err(error) = &result {
            if self
                .pending_workspace_highlight
                .as_ref()
                .is_some_and(|pending| pending.request_id == request_id)
            {
                self.pending_workspace_highlight = None;
            }
            let code = error.code.as_deref().unwrap_or("invalid_response");
            if !matches!(
                code,
                "confirmation_required" | "stale_content" | "stale_target"
            ) {
                let (kind, notice_code, title, body) = match code {
                    "endpoint_timeout" => (
                        ClientEndpointNoticeKind::Timeout,
                        pending.method_name.clone(),
                        "Server timed out",
                        format!("This server did not respond to {}.", pending.method_name),
                    ),
                    "endpoint_cancelled" => (
                        ClientEndpointNoticeKind::Unavailable,
                        "cancelled".to_owned(),
                        "Action interrupted",
                        error.message.clone(),
                    ),
                    "server_unavailable" => (
                        ClientEndpointNoticeKind::Unavailable,
                        "server".to_owned(),
                        "Server unavailable",
                        error.message.clone(),
                    ),
                    _ => (
                        ClientEndpointNoticeKind::Rejected,
                        format!("{}:{code}", pending.method_name),
                        "Action rejected",
                        error.message.clone(),
                    ),
                };
                self.push_endpoint_notice(kind, notice_code, title, body);
            }
        }
        match pending.kind {
            PendingEndpointKind::Generic => {}
            PendingEndpointKind::PaneLinkResolve { .. } => unreachable!("handled above"),
            PendingEndpointKind::ProductAnnouncementDismiss { version, id } => {
                return match result {
                    Ok(_) => (false, Vec::new()),
                    Err(_) => {
                        let key = (version.clone(), id.clone());
                        if self.dismissed_product_announcement.as_ref() == Some(&key) {
                            self.dismissed_product_announcement = None;
                        }
                        if self.overlay.is_none() {
                            if let Some(announcement) = self
                                .snapshot
                                .as_deref()
                                .and_then(|snapshot| snapshot.product_announcement.as_ref())
                                .filter(|announcement| {
                                    announcement.version == version && announcement.id == id
                                })
                            {
                                self.overlay = Some(ClientShellOverlay::ProductAnnouncement(
                                    product_announcement_state(announcement),
                                ));
                            }
                        }
                        (true, Vec::new())
                    }
                };
            }
            PendingEndpointKind::ReleaseNotesDismiss => {
                return match result {
                    Ok(_) => (false, Vec::new()),
                    Err(_) => {
                        if self.overlay.is_none() {
                            if let Some(notes) = self
                                .snapshot
                                .as_deref()
                                .and_then(|snapshot| snapshot.release_notes.as_ref())
                            {
                                self.overlay = Some(ClientShellOverlay::ReleaseNotes(
                                    release_notes_state(notes),
                                ));
                            }
                        }
                        (true, Vec::new())
                    }
                };
            }
            PendingEndpointKind::PopupCommand => {
                return match result {
                    Ok(_) => {
                        self.popup_pending_deadline =
                            Some(std::time::Instant::now() + std::time::Duration::from_secs(1));
                        (false, Vec::new())
                    }
                    Err(_) => {
                        self.popup_pending = false;
                        self.popup_pending_deadline = None;
                        (true, Vec::new())
                    }
                };
            }
            PendingEndpointKind::PaneScroll { pane_id, serial } => {
                let mut outcome = ClientShellInput::default();
                let repaint = self.complete_pane_scroll(pane_id, serial, result, &mut outcome);
                return (repaint, outcome.actions);
            }
            PendingEndpointKind::SelectionCopy => {
                return match result {
                    Ok(crate::api::schema::ResponseResult::PaneSelection { text, .. })
                        if !text.is_empty() =>
                    {
                        let repaint = self.show_copy_feedback(std::time::Instant::now());
                        (
                            repaint,
                            vec![ClientShellAction::ClipboardWrite(text.into_bytes())],
                        )
                    }
                    Ok(crate::api::schema::ResponseResult::PaneSelection { .. }) => {
                        (false, Vec::new())
                    }
                    Ok(_) => {
                        self.set_endpoint_error("endpoint returned an unexpected selection result");
                        (true, Vec::new())
                    }
                    Err(_) => (true, Vec::new()),
                };
            }
            PendingEndpointKind::WordSelection {
                pane_id,
                absolute_row,
                generation,
            } => {
                return self.complete_word_selection_row(pane_id, absolute_row, generation, result);
            }
            PendingEndpointKind::PaneLinkActivate {
                pane_id,
                inner_rect,
                fallback_events,
            } => {
                let completed_before_release = !fallback_events.iter().any(|event| {
                    event.kind
                        == crossterm::event::MouseEventKind::Up(crossterm::event::MouseButton::Left)
                });
                let replay = (self.config.mouse_capture
                    && self.mode == ClientShellMode::Terminal
                    && self.overlay.is_none()
                    && self
                        .hits
                        .panes
                        .iter()
                        .any(|hit| hit.pane_id == pane_id && hit.inner_rect == inner_rect))
                .then_some(fallback_events);
                if replay.is_none() {
                    self.url_click_consumes_until_up = completed_before_release;
                }
                let replay_action = |events: Option<Vec<crossterm::event::MouseEvent>>| {
                    events
                        .map(ClientShellAction::ReplayMouse)
                        .into_iter()
                        .collect()
                };
                return match result {
                    Ok(crate::api::schema::ResponseResult::PaneLinkActivated {
                        handled: true,
                        ..
                    }) => {
                        self.url_click_consumes_until_up = completed_before_release;
                        (false, Vec::new())
                    }
                    Ok(crate::api::schema::ResponseResult::PaneLinkActivated {
                        url: Some(url),
                        handled: false,
                    }) if crate::app::actions::safe_web_url(&url).is_some() && replay.is_some() => {
                        self.url_click_consumes_until_up = completed_before_release;
                        (false, vec![ClientShellAction::OpenSafeWebUrl(url)])
                    }
                    Ok(crate::api::schema::ResponseResult::PaneLinkActivated { .. }) => {
                        (false, replay_action(replay))
                    }
                    Ok(_) => {
                        self.set_endpoint_error("endpoint returned an unexpected link result");
                        (true, replay_action(replay))
                    }
                    Err(error) if error.code.as_deref() == Some("plugin_link_failed") => {
                        self.url_click_consumes_until_up = completed_before_release;
                        (true, Vec::new())
                    }
                    Err(error)
                        if matches!(
                            error.code.as_deref(),
                            Some("stale_content" | "stale_target" | "endpoint_cancelled")
                        ) =>
                    {
                        self.url_click_consumes_until_up = completed_before_release;
                        (false, Vec::new())
                    }
                    Err(_) => (true, replay_action(replay)),
                };
            }
            PendingEndpointKind::CopyMotion {
                pane_id,
                origin,
                session_generation,
            } => {
                let mut outcome = ClientShellInput::default();
                let (repaint, continue_queue) = match result {
                    Ok(crate::api::schema::ResponseResult::PaneCopyMotion {
                        pane_id: returned_pane_id,
                        cursor,
                        content_revision,
                    }) if returned_pane_id == pane_id => (
                        self.apply_copy_motion_target(
                            &pane_id,
                            origin,
                            cursor,
                            content_revision,
                            &mut outcome,
                        ),
                        true,
                    ),
                    Ok(crate::api::schema::ResponseResult::PaneCopyMotion { .. }) => (false, false),
                    Ok(_) => {
                        self.set_endpoint_error(
                            "endpoint returned an unexpected copy-motion result",
                        );
                        (true, false)
                    }
                    Err(_) => (true, false),
                };
                self.complete_copy_operation(session_generation, continue_queue, &mut outcome);
                return (repaint || outcome.repaint, outcome.actions);
            }
            PendingEndpointKind::CopySearch {
                pane_id,
                origin,
                query,
                direction,
                repeat,
                generation,
                session_generation,
            } => {
                let mut outcome = ClientShellInput::default();
                let (repaint, continue_queue) = match result {
                    Ok(crate::api::schema::ResponseResult::PaneCopySearch {
                        pane_id: returned_pane_id,
                        content_revision,
                        matches,
                        total,
                        current,
                        current_global,
                    }) if returned_pane_id == pane_id => {
                        let repaint = self.apply_copy_search_result(
                            &pane_id,
                            origin,
                            query,
                            direction,
                            repeat,
                            generation,
                            ClientCopySearchResult {
                                content_revision,
                                matches,
                                total,
                                current: current.and_then(|index| usize::try_from(index).ok()),
                                current_global,
                            },
                            &mut outcome,
                        );
                        if !repaint {
                            self.cancel_deferred_copy_after_search(generation);
                        }
                        (repaint, repaint)
                    }
                    Ok(crate::api::schema::ResponseResult::PaneCopySearch { .. }) => {
                        self.cancel_deferred_copy_after_search(generation);
                        (false, false)
                    }
                    Ok(_) => {
                        self.cancel_deferred_copy_after_search(generation);
                        self.set_endpoint_error(
                            "endpoint returned an unexpected copy-search result",
                        );
                        (true, false)
                    }
                    Err(_) => {
                        self.cancel_deferred_copy_after_search(generation);
                        (true, false)
                    }
                };
                self.complete_copy_operation(session_generation, continue_queue, &mut outcome);
                return (repaint || outcome.repaint, outcome.actions);
            }
            PendingEndpointKind::ReloadConfig => {
                let repaint = match result {
                    Ok(crate::api::schema::ResponseResult::ConfigReload { .. }) => false,
                    Ok(_) => {
                        self.set_endpoint_error(
                            "endpoint returned an unexpected config reload result",
                        );
                        true
                    }
                    Err(_) => true,
                };
                return (repaint, Vec::new());
            }
            PendingEndpointKind::LaunchToolTab { command } => {
                if let Ok(crate::api::schema::ResponseResult::TabCreated { root_pane, .. }) = result
                {
                    let mut outcome = ClientShellInput::default();
                    self.push_endpoint_method(
                        crate::api::schema::Method::PaneSendInput(
                            crate::api::schema::PaneSendInputParams {
                                pane_id: root_pane.pane_id,
                                text: command,
                                keys: vec!["Enter".to_string()],
                            },
                        ),
                        &mut outcome,
                    );
                    return (true, outcome.actions);
                }
                return (true, Vec::new());
            }
            PendingEndpointKind::LaunchDashboardRight {
                top_command,
                bottom_command,
            } => {
                if let Ok(crate::api::schema::ResponseResult::PaneInfo { pane }) = result {
                    let mut outcome = ClientShellInput::default();
                    let right_pane_id = pane.pane_id.clone();
                    self.push_endpoint_method(
                        crate::api::schema::Method::PaneSendInput(
                            crate::api::schema::PaneSendInputParams {
                                pane_id: right_pane_id.clone(),
                                text: top_command,
                                keys: vec!["Enter".to_string()],
                            },
                        ),
                        &mut outcome,
                    );
                    if let Some(bottom_cmd) = bottom_command {
                        let workspace_id = self
                            .snapshot
                            .as_deref()
                            .and_then(|s| s.focused_workspace_id.clone());
                        self.push_endpoint_method_with_kind(
                            crate::api::schema::Method::PaneSplit(
                                crate::api::schema::PaneSplitParams {
                                    workspace_id,
                                    target_pane_id: Some(right_pane_id),
                                    direction: crate::api::schema::SplitDirection::Down,
                                    ratio: Some(0.50),
                                    cwd: None,
                                    focus: false,
                                    right_click: Default::default(),
                                    env: Default::default(),
                                },
                            ),
                            PendingEndpointKind::LaunchDashboardBottom {
                                command: bottom_cmd,
                            },
                            &mut outcome,
                        );
                    }
                    return (true, outcome.actions);
                }
                return (true, Vec::new());
            }
            PendingEndpointKind::LaunchDashboardBottom { command } => {
                if let Ok(crate::api::schema::ResponseResult::PaneInfo { pane }) = result {
                    let mut outcome = ClientShellInput::default();
                    self.push_endpoint_method(
                        crate::api::schema::Method::PaneSendInput(
                            crate::api::schema::PaneSendInputParams {
                                pane_id: pane.pane_id,
                                text: command,
                                keys: vec!["Enter".to_string()],
                            },
                        ),
                        &mut outcome,
                    );
                    return (true, outcome.actions);
                }
                return (true, Vec::new());
            }
            kind @ (PendingEndpointKind::IntegrationList
            | PendingEndpointKind::IntegrationInstall) => {
                return self.handle_settings_endpoint_result(kind, result);
            }
            kind => {
                let mut outcome = ClientShellInput::default();
                let repaint = self.handle_worktree_endpoint_result(kind, result, &mut outcome);
                return (repaint || outcome.repaint, outcome.actions);
            }
        }
        let repaint = match result {
            Ok(_) => false,
            Err(error)
                if self.config.confirm_close
                    && error.code.as_deref() == Some("confirmation_required")
                    && pending.confirmation_workspace_id.is_some() =>
            {
                if let Some(workspace_id) = pending.confirmation_workspace_id {
                    self.open_confirm_close_overlay(workspace_id);
                }
                true
            }
            Err(_) => true,
        };
        (repaint, Vec::new())
    }

    pub(super) fn endpoint_method_for_action(
        &mut self,
        action: crate::input::KeybindAction,
    ) -> Option<crate::api::schema::Method> {
        use crate::api::schema::{
            Method, PaneDirection, PaneFocusDirectionParams, PaneResizeParams, PaneSplitParams,
            PaneSwapParams, PaneTarget, PaneZoomMode, PaneZoomParams, SplitDirection,
            TabCreateParams, TabMoveParams, TabTarget, WorkspaceTarget,
        };
        use crate::input::KeybindAction;

        let snapshot = self.snapshot.as_deref()?;
        let focused_workspace = snapshot.focused_workspace_id.clone()?;
        let focused_tab = snapshot.focused_tab_id.clone();
        let focused_pane = snapshot.focused_pane_id.clone();
        let direction = |action| match action {
            KeybindAction::FocusPaneLeft
            | KeybindAction::SwapPaneLeft
            | KeybindAction::ResizePaneLeft => Some(PaneDirection::Left),
            KeybindAction::FocusPaneDown
            | KeybindAction::SwapPaneDown
            | KeybindAction::ResizePaneDown => Some(PaneDirection::Down),
            KeybindAction::FocusPaneUp
            | KeybindAction::SwapPaneUp
            | KeybindAction::ResizePaneUp => Some(PaneDirection::Up),
            KeybindAction::FocusPaneRight
            | KeybindAction::SwapPaneRight
            | KeybindAction::ResizePaneRight => Some(PaneDirection::Right),
            _ => None,
        };

        match action {
            KeybindAction::FocusAgent(index) => {
                let agents = super::agent_sidebar::ordered_agent_pane_ids(
                    snapshot,
                    self.config.agent_panel_sort,
                );
                Some(Method::PaneFocus(PaneTarget {
                    pane_id: agents.get(index)?.clone(),
                }))
            }
            KeybindAction::PreviousAgent | KeybindAction::NextAgent => {
                let agents = super::agent_sidebar::ordered_agent_pane_ids(
                    snapshot,
                    self.config.agent_panel_sort,
                );
                if agents.is_empty() {
                    return None;
                }
                let current = agents.iter().position(|pane_id| {
                    Some(pane_id.as_str()) == snapshot.focused_pane_id.as_deref()
                });
                let next = match (current, action) {
                    (Some(current), KeybindAction::PreviousAgent) => {
                        (current + agents.len() - 1) % agents.len()
                    }
                    (Some(current), KeybindAction::NextAgent) => (current + 1) % agents.len(),
                    (None, KeybindAction::PreviousAgent) => agents.len() - 1,
                    (None, KeybindAction::NextAgent) => 0,
                    _ => unreachable!("relative agent action"),
                };
                let pane_id = agents[next].clone();
                if !self
                    .hits
                    .agents
                    .iter()
                    .any(|(_, visible_pane_id)| visible_pane_id == &pane_id)
                {
                    self.agent_scroll = next.min(self.hits.agent_max_scroll);
                }
                Some(Method::PaneFocus(PaneTarget { pane_id }))
            }
            KeybindAction::SwitchWorkspace(index) => {
                let entries = self.navigation_workspace_entries(snapshot);
                let workspace_id = snapshot
                    .workspaces
                    .get(entries.get(index)?.index)?
                    .workspace_id
                    .clone();
                self.reveal_workspace(&workspace_id);
                Some(Method::WorkspaceFocus(WorkspaceTarget { workspace_id }))
            }
            KeybindAction::PreviousWorkspace | KeybindAction::NextWorkspace => {
                let entries = self.navigation_workspace_entries(snapshot);
                if entries.is_empty() {
                    return None;
                }
                let current = entries
                    .iter()
                    .position(|entry| {
                        snapshot.workspaces[entry.index].workspace_id == focused_workspace
                    })
                    .unwrap_or(0);
                let delta = if action == KeybindAction::PreviousWorkspace {
                    -1
                } else {
                    1
                };
                let next = (current as isize + delta).rem_euclid(entries.len() as isize) as usize;
                let workspace_id = snapshot.workspaces[entries[next].index]
                    .workspace_id
                    .clone();
                self.reveal_workspace(&workspace_id);
                Some(Method::WorkspaceFocus(WorkspaceTarget { workspace_id }))
            }
            KeybindAction::SwitchTab(index) => {
                let tabs = snapshot
                    .tabs
                    .iter()
                    .filter(|tab| tab.workspace_id == focused_workspace)
                    .collect::<Vec<_>>();
                Some(Method::TabFocus(TabTarget {
                    tab_id: tabs.get(index)?.tab_id.clone(),
                }))
            }
            KeybindAction::PreviousTab | KeybindAction::NextTab => {
                let tabs = snapshot
                    .tabs
                    .iter()
                    .filter(|tab| tab.workspace_id == focused_workspace)
                    .collect::<Vec<_>>();
                let focused_tab = focused_tab?;
                let current = tabs.iter().position(|tab| tab.tab_id == focused_tab)?;
                let delta = if action == KeybindAction::PreviousTab {
                    -1
                } else {
                    1
                };
                let next = (current as isize + delta).rem_euclid(tabs.len() as isize) as usize;
                Some(Method::TabFocus(TabTarget {
                    tab_id: tabs[next].tab_id.clone(),
                }))
            }
            KeybindAction::MoveTabPrevious | KeybindAction::MoveTabNext => {
                let tabs = snapshot
                    .tabs
                    .iter()
                    .filter(|tab| tab.workspace_id == focused_workspace)
                    .collect::<Vec<_>>();
                if tabs.len() <= 1 {
                    return None;
                }
                let focused_tab = focused_tab?;
                let source = tabs.iter().position(|tab| tab.tab_id == focused_tab)?;
                let insert_index = if action == KeybindAction::MoveTabNext {
                    if source + 1 >= tabs.len() {
                        0
                    } else {
                        source + 2
                    }
                } else if source == 0 {
                    tabs.len()
                } else {
                    source - 1
                };
                Some(Method::TabMove(TabMoveParams {
                    tab_id: focused_tab,
                    insert_index,
                }))
            }
            KeybindAction::NewTab if !self.config.prompt_new_tab_name => {
                Some(Method::TabCreate(TabCreateParams {
                    workspace_id: Some(focused_workspace),
                    cwd: None,
                    focus: true,
                    label: None,
                    env: Default::default(),
                }))
            }
            KeybindAction::FocusPaneLeft
            | KeybindAction::FocusPaneDown
            | KeybindAction::FocusPaneUp
            | KeybindAction::FocusPaneRight => {
                Some(Method::PaneFocusDirection(PaneFocusDirectionParams {
                    pane_id: focused_pane,
                    direction: direction(action)?,
                }))
            }
            KeybindAction::SwapPaneLeft
            | KeybindAction::SwapPaneDown
            | KeybindAction::SwapPaneUp
            | KeybindAction::SwapPaneRight => Some(Method::PaneSwap(PaneSwapParams {
                pane_id: focused_pane,
                direction: Some(direction(action)?),
                source_pane_id: None,
                target_pane_id: None,
            })),
            KeybindAction::SplitVertical | KeybindAction::SplitHorizontal => {
                Some(Method::PaneSplit(PaneSplitParams {
                    workspace_id: Some(focused_workspace),
                    target_pane_id: focused_pane,
                    direction: if action == KeybindAction::SplitVertical {
                        SplitDirection::Right
                    } else {
                        SplitDirection::Down
                    },
                    ratio: None,
                    cwd: None,
                    focus: true,
                    right_click: Default::default(),
                    env: Default::default(),
                }))
            }
            KeybindAction::CyclePaneNext | KeybindAction::CyclePanePrevious => {
                let focused_tab = focused_tab?;
                let panes = snapshot
                    .panes
                    .iter()
                    .filter(|pane| pane.tab_id == focused_tab)
                    .collect::<Vec<_>>();
                if panes.is_empty() {
                    return None;
                }
                let focused_pane = focused_pane?;
                let current = panes
                    .iter()
                    .position(|pane| pane.pane_id == focused_pane)
                    .unwrap_or(0);
                let next = if action == KeybindAction::CyclePanePrevious {
                    (current + panes.len() - 1) % panes.len()
                } else {
                    (current + 1) % panes.len()
                };
                Some(Method::PaneFocus(PaneTarget {
                    pane_id: panes[next].pane_id.clone(),
                }))
            }
            KeybindAction::LastPane => {
                let pane_id = self.previous_pane_id.as_ref()?;
                if Some(pane_id.as_str()) == focused_pane.as_deref()
                    || !snapshot.panes.iter().any(|pane| &pane.pane_id == pane_id)
                {
                    return None;
                }
                Some(Method::PaneFocus(PaneTarget {
                    pane_id: pane_id.clone(),
                }))
            }
            KeybindAction::Zoom => Some(Method::PaneZoom(PaneZoomParams {
                pane_id: focused_pane,
                mode: PaneZoomMode::Toggle,
            })),
            KeybindAction::ClearPane => Some(Method::PaneClear(PaneTarget {
                pane_id: focused_pane?,
            })),
            KeybindAction::EditScrollback => Some(Method::PaneEditScrollback(PaneTarget {
                pane_id: focused_pane?,
            })),
            KeybindAction::ResizePaneLeft
            | KeybindAction::ResizePaneDown
            | KeybindAction::ResizePaneUp
            | KeybindAction::ResizePaneRight => Some(Method::PaneResize(PaneResizeParams {
                pane_id: focused_pane,
                direction: direction(action)?,
                amount: None,
            })),
            _ => None,
        }
    }

    pub(super) fn launch_tool_tab(
        &mut self,
        label: &str,
        command: &str,
        outcome: &mut ClientShellInput,
    ) {
        let workspace_id = self
            .snapshot
            .as_deref()
            .and_then(|snapshot| snapshot.focused_workspace_id.clone());
        self.push_endpoint_method_with_kind(
            crate::api::schema::Method::TabCreate(crate::api::schema::TabCreateParams {
                workspace_id,
                cwd: None,
                focus: true,
                label: Some(label.to_string()),
                env: Default::default(),
            }),
            PendingEndpointKind::LaunchToolTab {
                command: command.to_string(),
            },
            outcome,
        );
        outcome.repaint = true;
    }

    pub(super) fn activate_top_bar_action(
        &mut self,
        action: TopBarAction,
        outcome: &mut ClientShellInput,
    ) {
        match action {
            TopBarAction::SwitchChat => {
                self.set_chat_active(true, outcome);
            }
            TopBarAction::SwitchTerminal => {
                self.set_chat_active(false, outcome);
            }
            TopBarAction::BackToTerminal => {
                self.set_chat_active(false, outcome);
                self.focus_primary_terminal_tab(outcome);
            }
            TopBarAction::Tokens => {
                self.open_orchestrator_overlay();
                outcome.repaint = true;
            }
            TopBarAction::LocalAiPrompt => {
                self.open_model_picker_overlay();
                outcome.repaint = true;
            }
            TopBarAction::CommandPalette => {
                self.open_command_palette_overlay();
                outcome.repaint = true;
            }
        }
    }

    pub(super) fn submit_chat_input(&mut self, outcome: &mut ClientShellInput) {
        let text = self.chat.take_input();
        if text.is_empty() {
            return;
        }
        if let Some(parsed) = crate::client::chat::parse_slash_command(&text) {
            match parsed {
                Ok(action) => self.execute_chat_slash_command(action, outcome),
                Err(err) => {
                    self.chat.push_error(err);
                    outcome.repaint = true;
                }
            }
            return;
        }
        if self.chat.streaming {
            self.chat
                .push_system("Espera a que termine la respuesta actual o pulsa Esc para cancelar.");
            outcome.repaint = true;
            return;
        }
        if !self.live_telemetry.ai_online || self.live_telemetry.ai_base_url.is_empty() {
            self.telemetry_refresh_requested = true;
            self.chat.push_error(
                "No hay ningun modelo local activo. Inicia Ollama / LM Studio o pulsa Alt+M (/model) para elegir uno.",
            );
            outcome.repaint = true;
            return;
        }
        let Ok((addr, _, normalized_url)) = crate::client::local_ai_http::resolve_loopback_http_url(
            &self.live_telemetry.ai_base_url,
        ) else {
            self.chat.push_error(
                "La URL del modelo local no es loopback valida. Selecciona un modelo con Alt+M (/model).",
            );
            outcome.repaint = true;
            return;
        };
        let endpoint = crate::client::local_ai_http::LocalAiEndpoint {
            label: if self.live_telemetry.ai_label.is_empty() {
                "Local AI".to_string()
            } else {
                self.live_telemetry.ai_label.clone()
            },
            base_url: normalized_url,
            addr,
            model: self.live_telemetry.ai_model.clone(),
        };
        let cwd = self.snapshot.as_deref().and_then(|snap| {
            let ws_id = snap.focused_workspace_id.as_deref()?;
            snap.workspaces
                .iter()
                .find(|w| w.workspace_id == ws_id)
                .map(|w| w.label.as_str())
        });
        self.chat.queue_prompt(text, endpoint, cwd);
        outcome.repaint = true;
    }

    pub(super) fn execute_chat_slash_command(
        &mut self,
        action: crate::client::chat::ChatSlashAction,
        outcome: &mut ClientShellInput,
    ) {
        use crate::client::chat::ChatSlashAction;

        match action {
            ChatSlashAction::Help => {
                self.chat.push_system(
                    "Comandos del chat:\n\
                     /model         Abrir selector de modelos locales y agentes (Alt+M)\n\
                     /terminal      Cambiar a la terminal (Alt+C)\n\
                     /run <cmd>     Insertar un comando en la terminal sin ejecutarlo\n\
                     /agents        Abrir menu de agentes (Claude, Antigravity, Codex)\n\
                     /swarm         Abrir configurador de enjambre multi-agente\n\
                     /doctor        Diagnosticar servidores locales detectados\n\
                     /theme [name]  Cambiar tema visual (vesper, tokyo-night, nord...)\n\
                     /clear         Limpiar conversacion (Ctrl+L)",
                );
            }
            ChatSlashAction::Model => self.open_model_picker_overlay(),
            ChatSlashAction::Terminal => self.set_chat_active(false, outcome),
            ChatSlashAction::Run(cmd) => self.stage_command_to_terminal(&cmd, outcome),
            ChatSlashAction::Agents => self.open_agents_hub_overlay(),
            ChatSlashAction::Swarm => self.open_swarm_overlay(),
            ChatSlashAction::Doctor => {
                let catalog = crate::client::local_ai_http::discover_local_ai_catalog();
                let mut report = String::new();
                if let Some(ep) = catalog.active.as_ref() {
                    report.push_str(&format!(
                        "Activo: {} / {} ({})\n",
                        ep.label, ep.model, ep.base_url
                    ));
                } else {
                    report.push_str("Activo: ninguno\n");
                }
                report.push_str(&format!("Modelos encontrados: {}\n", catalog.models.len()));
                for line in &catalog.probe_diagnostics {
                    report.push_str("  - ");
                    report.push_str(line);
                    report.push('\n');
                }
                self.telemetry_refresh_requested = true;
                self.chat.push_system(report.trim_end().to_string());
            }
            ChatSlashAction::Clear => {
                self.cancel_chat_stream();
                self.chat.clear();
            }
            ChatSlashAction::Theme(maybe_name) => {
                if let Some(name) = maybe_name {
                    if let Some(canonical) = crate::config::canonical_theme_name(&name) {
                        self.save_settings_edit(
                            crate::config::ConfigEdit::Theme(canonical),
                            outcome,
                        );
                        self.chat
                            .push_system(format!("Tema cambiado a {canonical}."));
                    } else {
                        self.chat.push_error(format!(
                            "Tema desconocido: {name}. Prueba: vesper, tokyo-night, catppuccin, nord, gruvbox, rose-pine."
                        ));
                    }
                } else {
                    self.open_settings_overlay();
                    self.select_settings_section(ClientSettingsSection::Theme, outcome);
                }
            }
        }
        outcome.repaint = true;
    }

    pub(super) fn stage_last_chat_command(&mut self, outcome: &mut ClientShellInput) {
        let Some(extracted) = self.chat.last_command.clone() else {
            self.chat.push_system(
                "No hay ningun comando reciente en el chat. Usa /run <cmd> para insertar uno manualmente.",
            );
            outcome.repaint = true;
            return;
        };
        self.stage_command_to_terminal(&extracted.command, outcome);
    }

    pub(super) fn stage_command_to_terminal(
        &mut self,
        raw_command: &str,
        outcome: &mut ClientShellInput,
    ) {
        let clean = crate::client::local_ai_http::sanitize_untrusted_text(raw_command, false);
        if clean.is_empty() {
            return;
        }
        let dangerous = crate::client::inline_ai::is_dangerous_shell_command(&clean);
        let staged = if dangerous {
            format!("# [revisar] {clean}")
        } else {
            clean
        };
        self.set_chat_active(false, outcome);
        if let Some(pane_id) = self.focused_pane_id() {
            super::push_target_event(
                ClientInputTarget::Pane(pane_id),
                crate::protocol::ClientPaneInputEvent::TextCommit(staged),
                outcome,
            );
        }
        outcome.repaint = true;
    }

    pub(super) fn focus_primary_terminal_tab(&mut self, outcome: &mut ClientShellInput) {
        let Some(first_tab_id) = self.snapshot.as_deref().and_then(|snapshot| {
            let ws_id = snapshot.focused_workspace_id.as_deref()?;
            snapshot
                .tabs
                .iter()
                .find(|tab| tab.workspace_id == ws_id)
                .map(|tab| tab.tab_id.clone())
        }) else {
            return;
        };
        self.push_endpoint_method(
            crate::api::schema::Method::TabFocus(crate::api::schema::TabTarget {
                tab_id: first_tab_id,
            }),
            outcome,
        );
        outcome.repaint = true;
    }

    pub(super) fn open_orchestrator_overlay(&mut self) {
        self.overlay = Some(ClientShellOverlay::Orchestrator(
            ClientOrchestratorOverlay { selected: 0 },
        ));
    }

    pub(super) fn activate_orchestrator_node(&mut self, outcome: &mut ClientShellInput) {
        let selected = match self.overlay.as_ref() {
            Some(ClientShellOverlay::Orchestrator(orch)) => orch.selected,
            _ => return,
        };
        let node = self.snapshot.as_deref().and_then(|snapshot| {
            let nodes = render::velm_overlays::build_orchestrator_nodes(snapshot);
            if nodes.is_empty() {
                None
            } else {
                nodes.get(selected.min(nodes.len() - 1)).cloned()
            }
        });
        let Some(node) = node else {
            self.open_agents_hub_overlay();
            outcome.repaint = true;
            return;
        };
        if !node.is_agent {
            self.open_agents_hub_overlay();
            outcome.repaint = true;
            return;
        }
        self.overlay = None;
        if let Some(pane_id) = node.pane_id {
            self.push_endpoint_method(
                crate::api::schema::Method::PaneFocus(crate::api::schema::PaneTarget { pane_id }),
                outcome,
            );
        } else {
            self.push_endpoint_method(
                crate::api::schema::Method::WorkspaceFocus(crate::api::schema::WorkspaceTarget {
                    workspace_id: node.workspace_id,
                }),
                outcome,
            );
        }
        outcome.repaint = true;
    }

    pub(crate) fn sync_inline_ai_from_surface(&mut self) -> bool {
        let focused_pane_id = self.focused_pane_id();
        self.inline_ai.sync_from_surface(
            self.snapshot.as_deref(),
            self.pane_surface.as_ref(),
            focused_pane_id.as_deref(),
            &self.live_telemetry,
            std::time::Instant::now(),
        )
    }

    pub(super) fn focused_pane_supports_inline_ai(&self) -> bool {
        let Some(snapshot) = self.snapshot.as_deref() else {
            return false;
        };
        let Some(pane_id) = self.focused_pane_id() else {
            return false;
        };
        if snapshot.agents.iter().any(|agent| agent.pane_id == pane_id) {
            return false;
        }
        self.pane_surface.as_ref().is_none_or(|surface| {
            surface
                .panes
                .iter()
                .find(|pane| pane.pane_id == pane_id)
                .is_none_or(|pane| {
                    !pane.alternate_screen_active
                        && pane
                            .scroll
                            .is_none_or(|scroll| scroll.offset_from_bottom == 0)
                })
        })
    }

    pub(super) fn focused_pane_at_inline_ai_prompt(&self) -> bool {
        if !self.focused_pane_supports_inline_ai() {
            return false;
        }
        if self.inline_ai.active_ghost.is_some() || self.inline_ai.in_flight.is_some() {
            return true;
        }
        let focused_pane_id = self.focused_pane_id();
        crate::client::inline_ai::extract_focused_prompt_context(
            self.snapshot.as_deref(),
            self.pane_surface.as_ref(),
            focused_pane_id.as_deref(),
            self.inline_ai.prompt_anchor.as_ref(),
        )
        .is_some_and(|ctx| {
            ctx.rest_blank && !crate::client::inline_ai::is_secret_prompt(&ctx.prompt_prefix)
        })
    }

    fn apply_ghost_kind_to_pane(
        &mut self,
        pane_id: String,
        kind: &crate::client::inline_ai::InlineGhostKind,
        outcome: &mut ClientShellInput,
    ) -> bool {
        use crate::client::inline_ai::InlineGhostKind;

        match kind {
            InlineGhostKind::Suffix { suffix } => {
                if suffix.is_empty() {
                    return false;
                }
                super::push_target_event(
                    ClientInputTarget::Pane(pane_id),
                    crate::protocol::ClientPaneInputEvent::TextCommit(suffix.clone()),
                    outcome,
                );
            }
            InlineGhostKind::ReplaceLine {
                command,
                erase_chars,
                ..
            } => {
                for _ in 0..*erase_chars {
                    let key = crate::input::TerminalKey::new(
                        crossterm::event::KeyCode::Backspace,
                        crossterm::event::KeyModifiers::NONE,
                    );
                    if let Some(event) =
                        crate::protocol::ClientPaneInputEvent::from_terminal_key(key)
                    {
                        super::push_target_event(
                            ClientInputTarget::Pane(pane_id.clone()),
                            event,
                            outcome,
                        );
                    }
                }
                super::push_target_event(
                    ClientInputTarget::Pane(pane_id),
                    crate::protocol::ClientPaneInputEvent::TextCommit(command.clone()),
                    outcome,
                );
            }
        }
        self.inline_ai.line_dirty_by_typing = false;
        self.inline_ai.dismissed_input = None;
        outcome.repaint = true;
        true
    }

    pub(super) fn accept_inline_ai_ghost(&mut self, outcome: &mut ClientShellInput) -> bool {
        if !self.focused_pane_supports_inline_ai() {
            return false;
        }
        let Some(focused_pane_id) = self.focused_pane_id() else {
            return false;
        };
        let Some(ghost) = self.inline_ai.active_ghost.as_ref() else {
            return false;
        };
        if ghost.pane_id != focused_pane_id {
            return false;
        }
        let Some(ghost) = self.inline_ai.active_ghost.take() else {
            return false;
        };
        self.inline_ai.cancel_requests();
        self.apply_ghost_kind_to_pane(ghost.pane_id, &ghost.kind, outcome)
    }

    pub(super) fn dismiss_inline_ai_ghost(&mut self) -> bool {
        let had_ghost = self.inline_ai.active_ghost.is_some();
        let had_flight =
            self.inline_ai.in_flight.is_some() || self.inline_ai.pending_debounce.is_some();
        if let Some(ghost) = self.inline_ai.active_ghost.take() {
            self.inline_ai.dismissed_input = Some((ghost.pane_id, ghost.typed_input));
        } else if let Some(req) = self.inline_ai.in_flight.as_ref() {
            self.inline_ai.dismissed_input = Some((req.pane_id.clone(), req.typed_input.clone()));
        }
        self.inline_ai.cancel_requests();
        had_ghost || had_flight
    }

    pub(super) fn toggle_inline_ai_enabled(&mut self, outcome: &mut ClientShellInput) {
        use crate::client::inline_ai::{InlineAiPillTone, BANNER_SHORT_TTL};

        self.inline_ai.enabled = !self.inline_ai.enabled;
        if self.inline_ai.enabled {
            let msg = if self.live_telemetry.ai_online {
                format!(
                    " • IA inline activada ({}) — escribe en tu consola y acepta con Tab ",
                    self.live_telemetry.ai_source_badge()
                )
            } else {
                " • IA inline activada (pulsa Ctrl+G para conectar Ollama / ver estado) "
                    .to_string()
            };
            self.inline_ai
                .set_banner(msg, InlineAiPillTone::Online, BANNER_SHORT_TTL);
            self.sync_inline_ai_from_surface();
        } else {
            self.inline_ai.active_ghost = None;
            self.inline_ai.cancel_requests();
            self.inline_ai.set_banner(
                " o IA inline en pausa — pulsa Alt+I para reactivarla ",
                InlineAiPillTone::Muted,
                BANNER_SHORT_TTL,
            );
        }
        outcome.repaint = true;
    }

    pub(super) fn trigger_inline_ai_action(&mut self, outcome: &mut ClientShellInput) {
        use crate::client::inline_ai::{
            extract_focused_prompt_context, is_secret_prompt, try_spawn_background_ollama,
            InlineAiPillTone, InlineGhostKind, InlineGhostSuggestion, PendingAiRequest,
            BANNER_LONG_TTL, BANNER_SHORT_TTL,
        };

        if self.accept_inline_ai_ghost(outcome) {
            return;
        }

        let focused_pane_id = self.focused_pane_id();
        let prompt_ctx = extract_focused_prompt_context(
            self.snapshot.as_deref(),
            self.pane_surface.as_ref(),
            focused_pane_id.as_deref(),
            self.inline_ai.prompt_anchor.as_ref(),
        );

        if self.live_telemetry.ai_online {
            if let Some(ctx) = prompt_ctx
                .as_ref()
                .filter(|c| !c.typed_input.trim().is_empty() && !is_secret_prompt(&c.prompt_prefix))
            {
                let gen = self.inline_ai.allocate_generation();
                let req = PendingAiRequest {
                    generation: gen,
                    pane_id: ctx.pane_id.clone(),
                    cursor_x: ctx.cursor_x,
                    cursor_y: ctx.cursor_y,
                    typed_input: ctx.typed_input.clone(),
                    cwd: ctx.cwd.clone(),
                    shell_dialect: ctx.shell_dialect.clone(),
                    force_transform: true,
                    auto_apply: true,
                };
                self.inline_ai.pending_debounce = None;
                self.inline_ai.dismissed_input = None;
                self.inline_ai.in_flight = Some(req.clone());
                self.inline_ai.ready_dispatch = Some(req);
            } else {
                self.inline_ai.set_banner(
                    format!(
                        " ● IA activa ({}) — escribe comando o frase directo en el prompt y pulsa Tab (Alt+I pausa) ",
                        self.live_telemetry.ai_source_badge()
                    ),
                    InlineAiPillTone::Online,
                    BANNER_SHORT_TTL,
                );
            }
            outcome.repaint = true;
            return;
        }

        if self.live_telemetry.ai_server_up_no_model {
            if let Some(ctx) = prompt_ctx
                .as_ref()
                .filter(|c| c.typed_input.is_empty() && c.rest_blank)
            {
                self.inline_ai.active_ghost = Some(InlineGhostSuggestion {
                    pane_id: ctx.pane_id.clone(),
                    cursor_x: ctx.cursor_x,
                    cursor_y: ctx.cursor_y,
                    typed_input: String::new(),
                    kind: InlineGhostKind::Suffix {
                        suffix: "ollama pull llama3.2".to_string(),
                    },
                    source_label: "Ollama · instalar modelo".to_string(),
                });
            }
            self.inline_ai.set_banner(
                " ! Ollama encendido sin modelos — pulsa Tab para insertar `ollama pull llama3.2` y Enter ",
                InlineAiPillTone::Warning,
                BANNER_LONG_TTL,
            );
            outcome.repaint = true;
            return;
        }

        if try_spawn_background_ollama() {
            self.inline_ai.set_banner(
                " ... Iniciando Ollama en segundo plano (127.0.0.1:11434)... escribe en unos segundos ",
                InlineAiPillTone::Accent,
                BANNER_LONG_TTL,
            );
        } else {
            self.inline_ai.set_banner(
                " o IA local apagada (127.0.0.1:11434 / 1234) — inicia Ollama o LM Studio, o pulsa Alt+M ",
                InlineAiPillTone::Muted,
                BANNER_LONG_TTL,
            );
        }
        outcome.repaint = true;
    }

    pub(crate) fn tick_inline_ai(
        &mut self,
        now: std::time::Instant,
        worker: Option<&crate::client::inline_ai::InlineAiWorker>,
        outcome: &mut ClientShellInput,
    ) -> bool {
        use crate::client::inline_ai::{
            extract_focused_prompt_context, InlineAiPillTone, InlineGhostSuggestion,
            BANNER_LONG_TTL, BANNER_SHORT_TTL,
        };

        let mut repaint = false;
        if self
            .inline_ai
            .status_banner
            .as_ref()
            .is_some_and(|banner| now >= banner.expires_at)
        {
            self.inline_ai.status_banner = None;
            repaint = true;
        }

        if let Some((deadline, _)) = self.inline_ai.pending_debounce.as_ref() {
            if now >= *deadline {
                if let Some((_, req)) = self.inline_ai.pending_debounce.take() {
                    self.inline_ai.ready_dispatch = Some(req);
                }
            }
        }

        if let Some(req) = self.inline_ai.ready_dispatch.take() {
            if let Some(w) = worker {
                self.inline_ai.in_flight = Some(req.clone());
                w.submit(req, &self.live_telemetry);
                repaint = true;
            }
        }

        if let Some(w) = worker {
            while let Some(res) = w.try_recv() {
                let is_current = self
                    .inline_ai
                    .in_flight
                    .as_ref()
                    .is_some_and(|flight| flight.generation == res.generation);
                if !is_current {
                    continue;
                }
                self.inline_ai.in_flight = None;
                repaint = true;

                let focused_pane_id = self.focused_pane_id();
                let ctx = extract_focused_prompt_context(
                    self.snapshot.as_deref(),
                    self.pane_surface.as_ref(),
                    focused_pane_id.as_deref(),
                    self.inline_ai.prompt_anchor.as_ref(),
                );
                let Some(ctx) = ctx.filter(|c| {
                    c.pane_id == res.pane_id && c.typed_input == res.typed_input && c.rest_blank
                }) else {
                    continue;
                };

                match res.suggestion {
                    Ok(Some((kind, badge))) => {
                        if res.auto_apply {
                            self.apply_ghost_kind_to_pane(ctx.pane_id, &kind, outcome);
                            self.inline_ai.set_banner(
                                format!(
                                    " [ok] Comando sugerido ({badge}) — revísalo en tu prompt y pulsa Enter "
                                ),
                                InlineAiPillTone::Online,
                                BANNER_SHORT_TTL,
                            );
                        } else {
                            self.inline_ai.active_ghost = Some(InlineGhostSuggestion {
                                pane_id: ctx.pane_id,
                                cursor_x: ctx.cursor_x,
                                cursor_y: ctx.cursor_y,
                                typed_input: ctx.typed_input,
                                kind,
                                source_label: badge,
                            });
                        }
                    }
                    Ok(None) => {
                        if res.force_transform {
                            self.inline_ai.set_banner(
                                " ! El modelo local no devolvió un comando ejecutable para ese texto ",
                                InlineAiPillTone::Warning,
                                BANNER_LONG_TTL,
                            );
                        }
                    }
                    Err(err) => {
                        if res.force_transform {
                            self.inline_ai.set_banner(
                                format!(" ! IA local: {err} "),
                                InlineAiPillTone::Warning,
                                BANNER_LONG_TTL,
                            );
                        }
                    }
                }
            }
        }

        repaint
    }

    pub(super) fn open_model_picker_overlay(&mut self) {
        let rows = render::velm_overlays::build_model_picker_rows(&self.live_telemetry);
        let selected = rows
            .iter()
            .position(|row| match row {
                ModelPickerRowKind::LocalModel { model, .. } => {
                    self.live_telemetry.ai_online
                        && !self.live_telemetry.ai_model.is_empty()
                        && self.live_telemetry.ai_model.eq_ignore_ascii_case(model)
                }
                _ => false,
            })
            .unwrap_or(0);
        self.telemetry_refresh_requested = true;
        self.overlay = Some(ClientShellOverlay::ModelPicker(ClientModelPickerOverlay {
            query: String::new(),
            selected,
            rows,
            probe_summary: self.live_telemetry.ai_probe_summary.clone(),
            status_message: None,
        }));
    }

    pub(super) fn refresh_model_picker_overlay(&mut self) {
        let fresh = crate::client::live_telemetry::probe_once();
        let summary = fresh.ai_probe_summary.clone();
        let model_count = fresh.ai_models.len();
        self.set_live_telemetry(fresh);
        self.telemetry_refresh_requested = true;
        let rows = render::velm_overlays::build_model_picker_rows(&self.live_telemetry);
        if let Some(ClientShellOverlay::ModelPicker(picker)) = self.overlay.as_mut() {
            picker.rows = rows;
            picker.probe_summary = summary;
            picker.selected = picker.selected.min(picker.rows.len().saturating_sub(1));
            picker.status_message = Some(if model_count == 0 {
                "[ok] Escaneo completado · 0 modelos locales activos (Ollama :11434 / LM Studio :1234)"
                    .to_string()
            } else {
                format!("[ok] Escaneo completado · {model_count} modelo(s) local(es) detectado(s)")
            });
        }
    }

    pub(super) fn activate_model_picker_row(
        &mut self,
        row_idx: usize,
        outcome: &mut ClientShellInput,
    ) {
        use crate::client::inline_ai::{
            try_spawn_background_lmstudio, try_spawn_background_ollama, InlineAiPillTone,
            BANNER_LONG_TTL, BANNER_SHORT_TTL,
        };

        let row = match self.overlay.as_ref() {
            Some(ClientShellOverlay::ModelPicker(picker)) => picker.rows.get(row_idx).cloned(),
            _ => None,
        };
        let Some(row) = row else {
            return;
        };

        match row {
            ModelPickerRowKind::LocalModel {
                model,
                server_label,
                server_key,
                base_url,
                running,
            } => {
                self.save_settings_edit(
                    crate::config::ConfigEdit::TermAiModel {
                        enabled: true,
                        server: &server_key,
                        url: &base_url,
                        model: &model,
                    },
                    outcome,
                );
                self.inline_ai.clear_ephemeral();
                self.inline_ai.enabled = true;
                self.inline_ai.warned_no_model_once = false;
                self.live_telemetry.ai_label = server_label.clone();
                self.live_telemetry.ai_model = model.clone();
                self.live_telemetry.ai_base_url = base_url;
                self.live_telemetry.ai_online = running;
                self.live_telemetry.ai_server_up_no_model = false;
                self.telemetry_refresh_requested = true;
                self.overlay = None;

                if !running && server_key == "ollama" {
                    let started = try_spawn_background_ollama();
                    let msg = if started {
                        format!(
                            " ... Iniciando Ollama con `{model}` (chat + autocompletado Tab)... "
                        )
                    } else {
                        format!(
                            " o Modelo `{model}` seleccionado — inicia `ollama serve` para activarlo "
                        )
                    };
                    self.inline_ai
                        .set_banner(msg, InlineAiPillTone::Accent, BANNER_LONG_TTL);
                } else if !running && server_key == "lmstudio" {
                    let started = try_spawn_background_lmstudio();
                    let msg = if started {
                        format!(
                            " ... Iniciando servidor LM Studio para `{model}` (chat + autocompletado Tab)... "
                        )
                    } else {
                        format!(
                            " o Modelo `{model}` seleccionado — inicia el servidor local en LM Studio "
                        )
                    };
                    self.inline_ai
                        .set_banner(msg, InlineAiPillTone::Accent, BANNER_LONG_TTL);
                } else {
                    self.inline_ai.set_banner(
                        format!(" ● Activo (chat + autocompletado Tab): {server_label} · {model} "),
                        InlineAiPillTone::Online,
                        BANNER_SHORT_TTL,
                    );
                    self.sync_inline_ai_from_surface();
                }
                outcome.repaint = true;
            }
            ModelPickerRowKind::Agent { hub_index, .. } => {
                self.connect_and_launch_hub_agent(hub_index, outcome);
            }
            ModelPickerRowKind::InstallRecommended {
                ollama_tag,
                lmstudio_slug,
                ..
            } => {
                self.set_chat_active(false, outcome);
                let (tab_name, pull_cmd) = if let Some(ollama_exe) =
                    crate::integration::resolve_agent_executable(&["ollama"])
                {
                    (
                        "ollama-pull",
                        crate::integration::shell_quote_command(
                            &ollama_exe,
                            &["pull", &ollama_tag],
                        ),
                    )
                } else if let Some(lms_exe) =
                    crate::client::local_ai_http::resolve_lmstudio_cli_executable()
                {
                    (
                        "lms-get",
                        crate::integration::shell_quote_command(&lms_exe, &["get", &lmstudio_slug]),
                    )
                } else {
                    ("ollama-pull", format!("ollama pull {ollama_tag}"))
                };
                self.launch_tool_tab(tab_name, &pull_cmd, outcome);
            }
            ModelPickerRowKind::Rescan => {
                self.refresh_model_picker_overlay();
                outcome.repaint = true;
            }
        }
    }

    pub(super) fn open_agents_hub_overlay(&mut self) {
        let local_suite =
            crate::config::read_local_suite_settings_at(&self.config.local_config_path);
        let detected = render::velm_overlays::detect_hub_agent_states();
        self.overlay = Some(ClientShellOverlay::AgentsHub(ClientAgentsHubOverlay {
            selected: 0,
            detected,
            local_suite,
            status_message: None,
        }));
    }

    pub(super) fn toggle_hub_agent_autostart(
        &mut self,
        index: usize,
        outcome: &mut ClientShellInput,
    ) {
        let Some(spec) = render::velm_overlays::HUB_AGENTS.get(index) else {
            return;
        };
        let Some(ClientShellOverlay::AgentsHub(hub)) = self.overlay.as_ref() else {
            return;
        };
        let mut suite = hub.local_suite.clone();
        let next_agent = if suite.local_agent.trim() == spec.launch_cmd {
            ""
        } else {
            spec.launch_cmd
        };
        suite.local_agent = next_agent.to_string();
        let layout = suite.startup_layout.clone();
        if self.save_settings_edit(
            crate::config::ConfigEdit::TermStartup {
                auto_open_suite: suite.auto_open_suite,
                startup_layout: &layout,
                local_agent: next_agent,
            },
            outcome,
        ) {
            if let Some(ClientShellOverlay::AgentsHub(hub)) = self.overlay.as_mut() {
                hub.local_suite = suite;
                hub.status_message = Some(if next_agent.is_empty() {
                    format!("[ok] {} quitado del inicio automático", spec.label)
                } else {
                    format!("[ok] {} se abrirá al iniciar velm", spec.label)
                });
            }
        }
        outcome.repaint = true;
    }

    pub(super) fn connect_and_launch_hub_agent(
        &mut self,
        index: usize,
        outcome: &mut ClientShellInput,
    ) {
        let Some(spec) = render::velm_overlays::HUB_AGENTS.get(index) else {
            return;
        };

        // Always connect hooks locally via connect_or_install_target (auto-creates missing config dir)
        // and only send the daemon RPC when the active endpoint is online and advertises it.
        if let Some(target) = spec.integration {
            if self.active_endpoint_id.is_local() {
                let _ = crate::integration::connect_or_install_target(target);
            }
            let install_method = crate::api::schema::Method::IntegrationInstall(
                crate::api::schema::IntegrationInstallParams { target },
            );
            if self.endpoint_is_online(&self.active_endpoint_id)
                && self.supports_endpoint_method(&install_method)
            {
                self.push_endpoint_method_with_kind(
                    install_method,
                    PendingEndpointKind::IntegrationInstall,
                    outcome,
                );
            }
        } else if spec.key == "ollama" {
            self.save_settings_edit(
                crate::config::ConfigEdit::TermAi {
                    enabled: true,
                    server: "ollama",
                },
                outcome,
            );
        }

        self.overlay = None;
        let cmd = velm_self_shell_command(&["connect", spec.key, "--launch"]);
        self.launch_tool_tab(spec.key, &cmd, outcome);
        outcome.repaint = true;
    }

    pub(super) fn open_swarm_overlay(&mut self) {
        let detected_tools = render::velm_overlays::detect_local_cli_tools();
        self.overlay = Some(ClientShellOverlay::Swarm(ClientSwarmOverlay {
            selected: 0,
            agents: 2,
            preset_idx: 0,
            cli_idx: 0,
            worktrees: true,
            open_tokens: true,
            detected_tools,
        }));
    }

    pub(super) fn toggle_swarm_option(&mut self, index: usize, outcome: &mut ClientShellInput) {
        let Some(ClientShellOverlay::Swarm(swarm)) = self.overlay.as_mut() else {
            return;
        };
        swarm.selected = index.min(4);
        match index {
            0 => {
                swarm.agents = match swarm.agents {
                    2 => 3,
                    3 => 4,
                    _ => 2,
                };
            }
            1 => {
                swarm.preset_idx =
                    (swarm.preset_idx + 1) % render::velm_overlays::SWARM_PRESETS.len();
            }
            2 => {
                swarm.cli_idx = (swarm.cli_idx + 1) % render::velm_overlays::SWARM_CLIS.len();
            }
            3 => {
                swarm.worktrees = !swarm.worktrees;
            }
            4 => {
                swarm.open_tokens = !swarm.open_tokens;
            }
            _ => {}
        }
        outcome.repaint = true;
    }

    pub(super) fn confirm_launch_swarm(&mut self, outcome: &mut ClientShellInput) {
        let Some(ClientShellOverlay::Swarm(swarm)) = self.overlay.take() else {
            return;
        };
        let preset = render::velm_overlays::SWARM_PRESETS
            .get(swarm.preset_idx)
            .map(|(k, _)| *k)
            .unwrap_or("dev");
        let cli = render::velm_overlays::SWARM_CLIS
            .get(swarm.cli_idx)
            .map(|(k, _)| *k)
            .unwrap_or("auto");
        let agents_str = swarm.agents.to_string();
        let wt_flag = if swarm.worktrees {
            "--worktrees"
        } else {
            "--no-worktrees"
        };
        let mut args = vec![
            "swarm",
            "--yes",
            "--preset",
            preset,
            "--agents",
            agents_str.as_str(),
            "--cli",
            cli,
            wt_flag,
        ];
        if !swarm.open_tokens {
            args.push("--no-tokens");
        }
        let command = velm_self_shell_command(&args);
        self.launch_tool_tab("swarm", &command, outcome);
        outcome.repaint = true;
    }

    pub(super) fn open_tutorial_overlay(&mut self) {
        let local_suite =
            crate::config::read_local_suite_settings_at(&self.config.local_config_path);
        let selected = render::velm_overlays::TUTORIAL_THEMES
            .iter()
            .position(|name| name.eq_ignore_ascii_case(&self.config.theme_name))
            .unwrap_or(0);
        let detected_tools = render::velm_overlays::detect_local_cli_tools();
        self.overlay = Some(ClientShellOverlay::Tutorial(ClientTutorialOverlay {
            step: 0,
            selected,
            local_suite,
            detected_tools,
        }));
    }

    pub(super) fn open_command_palette_overlay(&mut self) {
        self.overlay = Some(ClientShellOverlay::CommandPalette(
            ClientCommandPaletteOverlay {
                query: String::new(),
                selected: 0,
            },
        ));
    }

    pub(super) fn tutorial_step_choice_count(step: usize) -> usize {
        match step {
            0 => render::velm_overlays::TUTORIAL_THEMES.len(),
            1 => render::velm_overlays::TUTORIAL_LAYOUTS.len(),
            2 => render::velm_overlays::TUTORIAL_AGENTS.len(),
            _ => 0,
        }
    }

    pub(super) fn apply_tutorial_choice(&mut self, index: usize, outcome: &mut ClientShellInput) {
        let Some(ClientShellOverlay::Tutorial(tutorial)) = self.overlay.as_mut() else {
            return;
        };
        let step = tutorial.step;
        tutorial.selected = index;
        let mut suite = tutorial.local_suite.clone();
        match step {
            0 => {
                if let Some(&theme_name) = render::velm_overlays::TUTORIAL_THEMES.get(index) {
                    self.save_settings_edit(crate::config::ConfigEdit::Theme(theme_name), outcome);
                }
            }
            1 => {
                if let Some(&(layout_key, _)) = render::velm_overlays::TUTORIAL_LAYOUTS.get(index) {
                    suite.startup_layout = layout_key.to_string();
                    suite.auto_open_suite = layout_key != "minimal";
                    let agent = suite.local_agent.clone();
                    if self.save_settings_edit(
                        crate::config::ConfigEdit::TermStartup {
                            auto_open_suite: suite.auto_open_suite,
                            startup_layout: layout_key,
                            local_agent: &agent,
                        },
                        outcome,
                    ) {
                        if let Some(ClientShellOverlay::Tutorial(t)) = self.overlay.as_mut() {
                            t.local_suite = suite;
                        }
                    }
                }
            }
            2 => {
                if let Some(&(agent_cmd, _)) = render::velm_overlays::TUTORIAL_AGENTS.get(index) {
                    suite.local_agent = agent_cmd.to_string();
                    let layout = suite.startup_layout.clone();
                    if self.save_settings_edit(
                        crate::config::ConfigEdit::TermStartup {
                            auto_open_suite: suite.auto_open_suite,
                            startup_layout: &layout,
                            local_agent: agent_cmd,
                        },
                        outcome,
                    ) {
                        if let Some(ClientShellOverlay::Tutorial(t)) = self.overlay.as_mut() {
                            t.local_suite = suite;
                        }
                    }
                }
            }
            _ => {}
        }
        outcome.repaint = true;
    }

    pub(super) fn advance_tutorial_step(&mut self, delta: isize, outcome: &mut ClientShellInput) {
        let Some(ClientShellOverlay::Tutorial(tutorial)) = self.overlay.as_mut() else {
            return;
        };
        if delta > 0 && tutorial.step >= 3 {
            self.overlay = None;
            outcome.repaint = true;
            return;
        }
        if delta < 0 && tutorial.step == 0 {
            self.overlay = None;
            outcome.repaint = true;
            return;
        }
        let next_step = (tutorial.step as isize + delta).clamp(0, 3) as usize;
        tutorial.step = next_step;
        tutorial.selected = match next_step {
            0 => render::velm_overlays::TUTORIAL_THEMES
                .iter()
                .position(|name| name.eq_ignore_ascii_case(&self.config.theme_name))
                .unwrap_or(0),
            1 => render::velm_overlays::TUTORIAL_LAYOUTS
                .iter()
                .position(|(k, _)| *k == tutorial.local_suite.startup_layout)
                .unwrap_or(0),
            2 => render::velm_overlays::TUTORIAL_AGENTS
                .iter()
                .position(|(k, _)| *k == tutorial.local_suite.local_agent.trim())
                .unwrap_or(0),
            _ => 0,
        };
        outcome.repaint = true;
    }

    pub(super) fn execute_palette_command(
        &mut self,
        item_idx: usize,
        outcome: &mut ClientShellInput,
    ) {
        let Some(item) = render::velm_overlays::PALETTE_ITEMS.get(item_idx) else {
            return;
        };
        self.overlay = None;
        use render::velm_overlays::PaletteCommandId as Cmd;
        match item.id {
            Cmd::ToggleChatTerminal => {
                self.set_chat_active(!self.chat.active, outcome);
            }
            Cmd::OpenModelPicker => self.open_model_picker_overlay(),
            Cmd::OpenAgentsHub => self.open_agents_hub_overlay(),
            Cmd::OpenOrchestrator => self.open_orchestrator_overlay(),
            Cmd::OpenSwarm => self.open_swarm_overlay(),
            Cmd::OpenRepos => {
                self.set_chat_active(false, outcome);
                self.launch_tool_tab("repos", "term-repos", outcome);
            }
            Cmd::OpenTokens => {
                self.set_chat_active(false, outcome);
                self.launch_tool_tab("tokens", "term-claude", outcome);
            }
            Cmd::OpenThemeSettings => {
                self.open_settings_overlay();
                self.select_settings_section(ClientSettingsSection::Theme, outcome);
            }
            Cmd::OpenTutorial => self.open_tutorial_overlay(),
            Cmd::SplitRight => {
                self.set_chat_active(false, outcome);
                self.record_binding(
                    crate::input::KeybindMatch::Action(crate::input::KeybindAction::SplitVertical),
                    outcome,
                );
            }
        }
        outcome.repaint = true;
    }

    pub(super) fn launch_dashboard_split(
        &mut self,
        want_claude: bool,
        want_repos: bool,
        outcome: &mut ClientShellInput,
    ) {
        let Some(snapshot) = self.snapshot.as_deref() else {
            return;
        };
        let workspace_id = snapshot.focused_workspace_id.clone();
        let target_pane_id = snapshot
            .panes
            .iter()
            .find(|p| p.focused)
            .or_else(|| snapshot.panes.first())
            .map(|p| p.pane_id.clone());

        let has_claude = want_claude && suite_binary_installed("term-claude");
        let has_repos = want_repos && suite_binary_installed("term-repos");
        let (top_command, bottom_command) = match (has_claude, has_repos) {
            (true, true) => ("term-claude".to_string(), Some("term-repos".to_string())),
            (true, false) => ("term-claude".to_string(), None),
            (false, true) => ("term-repos".to_string(), None),
            (false, false) => return,
        };

        self.push_endpoint_method_with_kind(
            crate::api::schema::Method::PaneSplit(crate::api::schema::PaneSplitParams {
                workspace_id,
                target_pane_id,
                direction: crate::api::schema::SplitDirection::Right,
                ratio: Some(0.58),
                cwd: None,
                focus: false,
                right_click: Default::default(),
                env: Default::default(),
            }),
            PendingEndpointKind::LaunchDashboardRight {
                top_command,
                bottom_command,
            },
            outcome,
        );
        outcome.repaint = true;
    }

    pub(crate) fn take_local_startup_actions(&mut self) -> Vec<ClientShellAction> {
        if self.startup_suite_dispatched {
            return Vec::new();
        }
        if self.active_endpoint_id != ClientEndpointId::Local || self.endpoints.len() > 1 {
            return Vec::new();
        }
        if std::env::var_os("VELM_NO_AUTO_DASHBOARD").is_some() {
            self.startup_suite_dispatched = true;
            return Vec::new();
        }
        let Some(snapshot) = self.snapshot.as_deref() else {
            return Vec::new();
        };
        self.startup_suite_dispatched = true;
        if snapshot.workspaces.len() != 1 || snapshot.tabs.len() != 1 || snapshot.panes.len() != 1 {
            return Vec::new();
        }

        let suite = crate::config::read_local_suite_settings_at(&self.config.local_config_path);
        let mut outcome = ClientShellInput::default();
        if suite.auto_open_suite {
            match suite.startup_layout.as_str() {
                "dashboard" => {
                    self.launch_dashboard_split(
                        suite.claude_enabled,
                        suite.repos_enabled,
                        &mut outcome,
                    );
                }
                "tabs" => {
                    if suite.repos_enabled && suite_binary_installed("term-repos") {
                        self.launch_tool_tab("repos", "term-repos", &mut outcome);
                    }
                    if suite.claude_enabled && suite_binary_installed("term-claude") {
                        self.launch_tool_tab("tokens", "term-claude", &mut outcome);
                    }
                }
                _ => {}
            }
        }
        let local_agent = suite.local_agent.trim();
        if !local_agent.is_empty() {
            self.launch_tool_tab("agente", local_agent, &mut outcome);
        }
        outcome.actions
    }
}

fn velm_self_shell_command(args: &[&str]) -> String {
    if let Ok(exe) = std::env::current_exe() {
        let is_velm_bin = exe
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("velm") || s.eq_ignore_ascii_case("herdr"));
        if is_velm_bin && exe.is_file() {
            return crate::integration::shell_quote_command(&exe, args);
        }
    }
    let mut out = String::from("velm");
    for arg in args {
        out.push(' ');
        out.push_str(arg);
    }
    out
}

fn suite_binary_installed(name: &str) -> bool {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join(name).is_file() {
                return true;
            }
            #[cfg(windows)]
            if dir.join(format!("{name}.exe")).is_file() {
                return true;
            }
        }
    }
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path_var) {
        if dir.join(name).is_file() {
            return true;
        }
        #[cfg(windows)]
        {
            for ext in [".exe", ".cmd", ".bat"] {
                if dir.join(format!("{name}{ext}")).is_file() {
                    return true;
                }
            }
        }
    }
    false
}
