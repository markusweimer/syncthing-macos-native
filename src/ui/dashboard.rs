use crate::app::{DeviceState, FolderState, Message};
use iced::{
    widget::{button, column, container, horizontal_rule, row, scrollable, text, Space},
    Alignment, Color, Element, Length, Padding,
};

pub fn view<'a>(
    version: Option<&'a str>,
    my_id: Option<&'a str>,
    folders: &'a [FolderState],
    devices: &'a [DeviceState],
    connected: bool,
) -> Element<'a, Message> {
    let header = {
        let title = text("Syncthing").size(20);
        let ver = text(version.unwrap_or("connecting…")).size(13);
        let id_label = my_id
            .map(|id| {
                let short = &id[id.len().saturating_sub(7)..];
                format!("ID: …{short}")
            })
            .unwrap_or_default();
        let id_text = text(id_label).size(12);

        row![
            title,
            Space::with_width(Length::Fill),
            column![ver, id_text].align_x(Alignment::End),
        ]
        .align_y(Alignment::Center)
        .padding(Padding::new(12.0))
    };

    let folders_section = {
        let heading = text("Folders").size(16);
        let rows: Vec<Element<'_, Message>> = if folders.is_empty() {
            vec![text("No folders configured").size(13).into()]
        } else {
            folders.iter().map(folder_row).collect()
        };
        column![heading]
            .extend(rows)
            .spacing(4)
            .padding(Padding::new(12.0))
    };

    let devices_section = {
        let heading = text("Devices").size(16);
        let rows: Vec<Element<'_, Message>> = if devices.is_empty() {
            vec![text("No other devices").size(13).into()]
        } else {
            devices.iter().map(device_row).collect()
        };
        column![heading]
            .extend(rows)
            .spacing(4)
            .padding(Padding::new(12.0))
    };

    let actions = row![
        button("Pause All").on_press(Message::PauseAll),
        button("Resume All").on_press(Message::ResumeAll),
        button("Rescan All").on_press(Message::RescanAll),
        button("Restart").on_press(Message::Restart),
    ]
    .spacing(8)
    .padding(Padding::new(12.0));

    let status_dot = if connected { "●" } else { "○" };
    let status_label = if connected { "Connected" } else { "Disconnected" };
    let status_bar = container(
        text(format!("{status_dot} {status_label}")).size(12),
    )
    .padding(Padding::from([4, 12]));

    let body = column![
        header,
        horizontal_rule(1),
        scrollable(
            column![folders_section, horizontal_rule(1), devices_section]
        )
        .height(Length::Fill),
        horizontal_rule(1),
        actions,
        status_bar,
    ]
    .height(Length::Fill);

    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn folder_row(f: &FolderState) -> Element<'_, Message> {
    let label = if f.config.label.is_empty() {
        &f.config.id
    } else {
        &f.config.label
    };
    let name = text(label).size(14);
    let path = text(&f.config.path)
        .size(11)
        .color(Color::from_rgb(0.5, 0.5, 0.5));

    let state_str = f.status.as_ref().map(|s| s.state.as_str()).unwrap_or("?");
    let (badge_color, badge_label) = if f.config.paused {
        (Color::from_rgb(0.6, 0.6, 0.6), "Paused")
    } else {
        match state_str {
            "idle" => (Color::from_rgb(0.3, 0.7, 0.3), "Idle"),
            "syncing" => (Color::from_rgb(0.1, 0.6, 0.9), "Syncing"),
            "scanning" => (Color::from_rgb(0.9, 0.7, 0.1), "Scanning"),
            "error" => (Color::from_rgb(0.9, 0.2, 0.2), "Error"),
            other => (Color::from_rgb(0.6, 0.6, 0.6), other),
        }
    };

    let pct = f
        .status
        .as_ref()
        .map(|s| format!("{:.0}%", s.completion_pct()))
        .unwrap_or_default();

    let badge = status_badge(badge_label, badge_color);

    let content = row![
        column![name, path].spacing(2),
        Space::with_width(Length::Fill),
        text(pct).size(13),
        badge,
    ]
    .align_y(Alignment::Center)
    .spacing(8)
    .padding(Padding::from([4, 0]));

    button(content)
        .on_press(Message::OpenFolder(f.config.path.clone()))
        .style(button::text)
        .width(Length::Fill)
        .into()
}

fn device_row(d: &DeviceState) -> Element<'_, Message> {
    let display_name = if d.config.name.is_empty() {
        "Unknown Device"
    } else {
        &d.config.name
    };
    let name = text(display_name).size(14);

    let id = &d.config.device_id;
    let short_id = text(format!("…{}", &id[id.len().saturating_sub(7)..]))
        .size(11)
        .color(Color::from_rgb(0.5, 0.5, 0.5));

    let (color, label) = if d.connected {
        (Color::from_rgb(0.3, 0.7, 0.3), "Connected")
    } else {
        (Color::from_rgb(0.6, 0.6, 0.6), "Disconnected")
    };

    row![
        column![name, short_id].spacing(2),
        Space::with_width(Length::Fill),
        status_badge(label, color),
    ]
    .align_y(Alignment::Center)
    .spacing(8)
    .padding(Padding::from([4, 0]))
    .into()
}

fn status_badge(label: &str, color: Color) -> Element<'_, Message> {
    container(text(label).size(11).color(Color::WHITE))
        .style(move |_theme: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(color)),
            border: iced::Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .padding(Padding::from([2, 6]))
        .into()
}
