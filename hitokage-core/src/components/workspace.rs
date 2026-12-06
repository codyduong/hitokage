use super::base::{Base, BaseMsgHook, BaseProps};
use crate::event::STATE;
use crate::handlebar::register_hitokage_helpers;
use crate::{generate_base_match_arms, prepend_css_class, prepend_css_class_to_model, set_initial_base_props};
use anyhow::Context;
use gtk4::prelude::*;
use gtk4::Constraint;
use gtk4::ConstraintLayout;
use handlebars::Handlebars;
use relm4::prelude::*;
use relm4::ComponentParts;
use relm4::ComponentSender;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::Mutex;

type WorkspaceState = (Option<String>, bool, bool);

#[derive(Debug, Clone)]
pub enum WorkspaceMsgHook {
  BaseHook(BaseMsgHook),
  GetItemHeight(Sender<u32>),
  SetItemHeight(u32),
  GetItemWidth(Sender<u32>),
  SetItemWidth(u32),
}

#[derive(Debug, Clone)]
pub enum WorkspaceMsg {
  Workspaces(Vec<WorkspaceState>),
  FocusWorkspace(usize),
  LuaHook(WorkspaceMsgHook),
}

#[derive(Debug, Deserialize, Serialize)]
pub struct WorkspaceProps {
  item_width: Option<u32>,
  item_height: Option<u32>,
  format: Option<String>,
  #[serde(flatten)]
  base: BaseProps,
}

pub struct Workspace {
  flowbox: gtk4::FlowBox,
  id: u32, // win id
  // workspaces: Vec<WorkspaceState>,
  constraint_layout: ConstraintLayout,
  workspaces_to_check_constraints: Rc<Mutex<HashMap<i32, Vec<Constraint>>>>, // this maps a workspace id to the constraints that should be reevaluated every workspace change

  item_width: i32,
  item_height: i32,
  format: Option<String>,
  base: Base,
}

#[relm4::component(pub)]
impl Component for Workspace {
  type Input = WorkspaceMsg;
  type Output = ();
  type Init = (WorkspaceProps, u32); // win id
  type CommandOutput = ();

  view! {
    #[root]
    gtk::Box {
      #[name="flowbox"]
      gtk::FlowBox {
        set_height_request: 16,
        set_hexpand: true,
        set_vexpand: true,
      },
    },
  }

  fn init(propst: Self::Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
    let (props, id) = propst;

    let widgets = view_output!();
    let flowbox = widgets.flowbox.clone();

    {
      let sender = sender.clone();
      flowbox.connect_selected_children_changed(move |root| {
        if let Some(child) = root
          .clone()
          .downcast::<gtk::FlowBox>()
          .unwrap()
          .selected_children()
          .first()
        {
          let workspace_index = child.index();

          sender.input(WorkspaceMsg::FocusWorkspace(workspace_index as usize))
        }
      });
    }

    let constraint_layout = ConstraintLayout::new();
    flowbox.set_layout_manager(Some(constraint_layout.clone()));

    let item_width = props.item_width.unwrap_or(16) as i32;
    let item_height = props.item_height.unwrap_or(16) as i32;

    let mut model = Workspace {
      flowbox: flowbox.clone(),
      id,
      constraint_layout,
      workspaces_to_check_constraints: Rc::new(Mutex::new(HashMap::new())),
      item_width,
      item_height,
      base: props.base.clone().into(),
      format: props.format.clone(),
    };

    prepend_css_class_to_model!("workspace", model, root);
    set_initial_base_props!(model, root, props.base);

    // relm4 runs this inside the App's update, where a panic would end the App's message loop.
    STATE.subscribe_optional(sender.input_sender(), move |state| {
      // TODO @codyduong change this to only care about change_workspace events.
      match get_workspaces(state, id, &props.format) {
        Ok(workspaces) => Some(WorkspaceMsg::Workspaces(workspaces)),
        Err(err) => {
          log::warn!("Keeping the last workspaces; cannot read komorebi state for monitor {id}: {err:#}");
          None
        }
      }
    });

    ComponentParts { model, widgets }
  }

  fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>, root: &Self::Root) {
    match msg {
      WorkspaceMsg::Workspaces(workspaces) => {
        update_workspaces(
          &self.flowbox,
          &workspaces,
          &self.constraint_layout,
          Rc::clone(&self.workspaces_to_check_constraints),
          self.item_width,
          self.item_height,
        );
      }
      WorkspaceMsg::FocusWorkspace(i) => {
        let state = STATE.read();
        match get_workspaces(&state, self.id, &self.format) {
          Ok(workspaces) => {
            if let Some((workspace_index, _)) = workspaces.iter().enumerate().find(|(_, workspace)| workspace.1) {
              if workspace_index != i {
                log::info!("hitokage is focusing workspace {}", i);
                let _ = komorebi_client::send_message(&komorebi_client::SocketMessage::FocusWorkspaceNumber(i));
              }
            } else {
              log::error!("We failed to find any focused workspace? What happened!")
            }
          }
          Err(err) => log::warn!("Not focusing workspace {i}; cannot read komorebi state: {err:#}"),
        }
      }
      WorkspaceMsg::LuaHook(hook) => match hook {
        WorkspaceMsgHook::BaseHook(base) => {
          generate_base_match_arms!(self, "workspace", root, base)
        }
        WorkspaceMsgHook::GetItemHeight(tx) => {
          tx.send(self.item_width as u32).unwrap();
        }
        WorkspaceMsgHook::SetItemHeight(item_height) => {
          self.item_width = item_height as i32;
          let state = STATE.read();
          match get_workspaces(&state, self.id, &self.format) {
            Ok(workspaces) => update_workspaces(
              &self.flowbox,
              &workspaces,
              &self.constraint_layout,
              Rc::clone(&self.workspaces_to_check_constraints),
              self.item_width,
              self.item_height,
            ),
            Err(err) => log::warn!("Not resizing workspaces until komorebi state is readable: {err:#}"),
          }
        }
        WorkspaceMsgHook::GetItemWidth(tx) => {
          tx.send(self.item_width as u32).unwrap();
        }
        WorkspaceMsgHook::SetItemWidth(item_width) => {
          self.item_width = item_width as i32;
          let state = STATE.read();
          match get_workspaces(&state, self.id, &self.format) {
            Ok(workspaces) => update_workspaces(
              &self.flowbox,
              &workspaces,
              &self.constraint_layout,
              Rc::clone(&self.workspaces_to_check_constraints),
              self.item_width,
              self.item_height,
            ),
            Err(err) => log::warn!("Not resizing workspaces until komorebi state is readable: {err:#}"),
          }
        }
      },
    }
  }
}

// get workspace from komorebi
fn get_workspaces(
  state: &serde_json::Value,
  monitor_id: u32,
  format: &Option<String>,
) -> anyhow::Result<Vec<WorkspaceState>> {
  let mut workspaces_vec: Vec<WorkspaceState> = Vec::new();

  let monitors = state
    .get("monitors")
    .context("Missing 'monitors'")?
    .as_object()
    .context("Invalid 'monitors' format")?;

  let elements = monitors
    .get("elements")
    .context("Missing 'elements' in 'monitors'")?
    .as_array()
    .context("Invalid 'elements' format in 'monitors'")?;

  let monitor = elements
    .iter()
    .find(|monitor| {
      monitor
        .as_object()
        .and_then(|v| v.get("id"))
        .and_then(|v| v.as_u64())
        .map(|id| id == monitor_id as u64)
        .unwrap_or(false)
    })
    .context("Monitor with specified ID not found")?;

  let workspaces = monitor.get("workspaces").context("Missing 'workspaces' in monitor")?;

  let elements = workspaces
    .get("elements")
    .context("Missing 'elements' in 'workspaces'")?
    .as_array()
    .context("Invalid 'elements' format in 'workspaces'")?;

  for (index, workspace) in elements.iter().enumerate() {
    let name = {
      let name = workspace.get("name").and_then(|v| v.as_str()).map(String::from);

      if let Some(ref format) = format {
        let reg = register_hitokage_helpers(Handlebars::new());

        let mut args = HashMap::new();
        args.insert("name", name.clone().unwrap_or_default());
        args.insert("index", index.to_string());

        match reg.render_template(format, &args) {
          Ok(name) => Some(name),
          Err(err) => {
            log::error!("{:?}", err);
            name
          }
        }
      } else {
        name
      }
    };

    // check if we actually have anything in the workspace, if not don't show it
    let has_content = workspace
      .get("containers")
      .and_then(|v| v.as_object())
      .and_then(|v| v.get("elements"))
      .and_then(|v| v.as_array())
      .map_or(false, |elements| !elements.is_empty())
      || workspace
        .get("floating_windows")
        .and_then(|v| v.as_array())
        .map_or(false, |floating| !floating.is_empty());

    workspaces_vec.push((name, false, has_content));
  }

  if let Some(focused) = workspaces.get("focused").and_then(|v| v.as_u64()).map(|v| v as usize) {
    if let Some(workspace_possible) = workspaces_vec.get(focused) {
      workspaces_vec[focused] = (workspace_possible.0.clone(), true, true);
    }
  }

  Ok(workspaces_vec)
}

fn update_workspaces(
  flowbox: &gtk4::FlowBox,
  workspaces: &[WorkspaceState],
  constraints_layout: &ConstraintLayout,
  workspaces_to_check_constraints_guard: Rc<Mutex<HashMap<i32, Vec<Constraint>>>>,
  width: i32,
  height: i32,
) {
  let mut i = 0;
  loop {
    match flowbox.child_at_index(i as i32) {
      Some(child) => match workspaces.get(i) {
        Some((name, is_focused, is_visible)) => {
          match child.first_child().and_downcast::<gtk4::Label>() {
            Some(label) => label.set_label(&name.clone().unwrap_or((i + 1).to_string())),
            None => log::warn!("Workspace {} has no label to rename", i + 1),
          }
          child.set_visible(*is_focused || *is_visible);
          if *is_focused {
            flowbox.select_child(&child);
          } else {
            flowbox.unselect_child(&child);
          }
        }
        None => flowbox.remove(&child),
      },
      None => match workspaces.get(i) {
        Some((name, is_focused, _)) => {
          let label = gtk::Label::new(Some(&name.clone().unwrap_or((i + 1).to_string())));
          label.set_hexpand(false);
          label.set_vexpand(false);
          flowbox.append(&label);
          match flowbox.child_at_index(i as i32) {
            Some(child) => {
              if *is_focused {
                flowbox.select_child(&child);
              }
              child.set_size_request(width, height);
              child.add_css_class("workspacechild");
            }
            None => log::warn!("Workspace {} was appended but the flowbox has no child for it", i + 1),
          }
        }
        None => break,
      },
    }

    if let Some(child) = flowbox.child_at_index(i as i32) {
      let mut workspaces_to_check_constraints = workspaces_to_check_constraints_guard
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

      if let Some(constraints) = workspaces_to_check_constraints.get_mut(&(i as i32)) {
        for constraint in constraints.drain(..) {
          // log::debug!("[Workspace] removing constraint {:?}", constraint);
          constraints_layout.remove_constraint(&constraint);
        }
      }

      let flowbox_style = flowbox.style_context();
      let flowbox_padding = flowbox_style.padding();
      let child_style = child.style_context();
      let child_margin = child_style.margin();

      child.set_size_request(width + child_margin.left() as i32 + child_margin.right() as i32, height);

      let mut to_check_constraints: Vec<Constraint> = Vec::new();

      let first_visible_or_focused = workspaces
        .iter()
        .position(|(_, is_focused, is_visible)| *is_visible || *is_focused);

      if let Some(first) = first_visible_or_focused {
        if i == first {
          let constraint = Constraint::new(
            Some(&child),
            gtk4::ConstraintAttribute::Left,
            gtk4::ConstraintRelation::Eq,
            Some(flowbox),
            gtk4::ConstraintAttribute::Left,
            1.0,
            std::cmp::max(flowbox_padding.left(), child_margin.left()) as f64,
            1000000000,
          );

          to_check_constraints.push(constraint);
        }
      }

      let prev_visible = find_first_visible_previous_sibling(&gtk4::Widget::from(child.clone()));

      if i != 0 {
        if let Some(prev) = prev_visible {
          let constraint = Constraint::new(
            Some(&child),
            gtk4::ConstraintAttribute::Left,
            gtk4::ConstraintRelation::Eq,
            Some(&prev),
            gtk4::ConstraintAttribute::Right,
            1.0,
            0.0,
            1001001000,
          );

          to_check_constraints.push(constraint);
        }
      }

      let last_visible_or_focused = workspaces
        .iter()
        .rposition(|(_, is_focused, is_visible)| *is_visible || *is_focused);

      if let Some(last) = last_visible_or_focused {
        if i == last {
          let constraint = Constraint::new(
            Some(flowbox),
            gtk4::ConstraintAttribute::Right,
            gtk4::ConstraintRelation::Eq,
            Some(&child),
            gtk4::ConstraintAttribute::Right,
            1.0,
            std::cmp::max(flowbox_padding.right(), child_margin.right()) as f64,
            1000000000,
          );

          to_check_constraints.push(constraint);
        }
      }

      for constraint in &to_check_constraints {
        // log::debug!("[Workspace] adding constraint {:?}", constraint);
        constraints_layout.add_constraint(constraint.clone());
      }

      workspaces_to_check_constraints.insert(i as i32, to_check_constraints);
    }

    i += 1;
  }

  flowbox.show();
}

fn find_first_visible_previous_sibling(child: &gtk4::Widget) -> Option<gtk4::Widget> {
  let mut prev_sibling = child.prev_sibling();
  while let Some(ref sibling) = prev_sibling {
    if sibling.is_visible() {
      return Some(sibling.clone());
    }
    prev_sibling = sibling.prev_sibling();
  }
  None
}

#[cfg(test)]
mod tests {
  use super::get_workspaces;
  use serde_json::json;

  fn state_with_monitor(monitor_id: u32) -> serde_json::Value {
    json!({
      "monitors": {
        "elements": [{
          "id": monitor_id,
          "workspaces": {
            "focused": 1,
            "elements": [
              { "name": "one", "containers": { "elements": [] }, "floating_windows": [] },
              { "name": "two", "containers": { "elements": [] }, "floating_windows": [] }
            ]
          }
        }],
        "focused": 0
      }
    })
  }

  #[test]
  fn reads_the_workspaces_of_the_bars_monitor() {
    let workspaces = get_workspaces(&state_with_monitor(7), 7, &None).unwrap();
    assert_eq!(
      workspaces,
      vec![
        (Some("one".to_string()), false, false),
        (Some("two".to_string()), true, true)
      ]
    );
  }

  #[test]
  fn rejects_a_state_without_the_bars_monitor() {
    let err = get_workspaces(&state_with_monitor(7), 8, &None).unwrap_err();
    assert_eq!(err.to_string(), "Monitor with specified ID not found");
  }

  #[test]
  fn rejects_a_state_with_no_monitors() {
    let mut state = state_with_monitor(7);
    state["monitors"]["elements"] = json!([]);
    let err = get_workspaces(&state, 7, &None).unwrap_err();
    assert_eq!(err.to_string(), "Monitor with specified ID not found");
  }
}
