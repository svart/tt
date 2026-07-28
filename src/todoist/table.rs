use super::{Column, TaskItem, cell, resolve_columns};
use crate::cli::TaskTableArgs;
use anyhow::Result;
use tabled::builder::Builder;
use tabled::grid::util::string::get_text_width;
use tabled::settings::object::{Columns, Object, Rows};
use tabled::settings::style::Border;
use tabled::settings::{Modify, Padding, Span, Style, Width};

pub(super) fn render_sectioned_text_table(
    sections: &[(String, Vec<TaskItem>)],
    table_options: &TaskTableArgs,
    configured: Option<&[String]>,
) -> Result<()> {
    let defaults = [
        Column::Id,
        Column::Date,
        Column::State,
        Column::Type,
        Column::Prio,
        Column::Tags,
        Column::Project,
        Column::Heading,
    ];
    let configured = configured
        .map(|values| {
            values
                .iter()
                .map(|value| Column::parse(value))
                .collect::<Result<Vec<_>>>()
        })
        .transpose()?;
    let columns = resolve_columns(
        table_options.columns.as_deref(),
        configured.as_deref().unwrap_or(&defaults),
    )?;
    let widths = agenda_column_widths(sections, &columns);
    let section_width = widths.iter().sum::<usize>() + table_padding_width(columns.len());

    let mut builder = Builder::new();
    builder.push_record(columns.iter().map(|column| column.name()));
    let mut section_rows = Vec::new();
    let mut item_rows = Vec::new();
    let mut row = 1;
    for (label, items) in sections.iter().filter(|(_, items)| !items.is_empty()) {
        let mut delimiter = vec![String::new(); columns.len()];
        delimiter[0] = section_top_delimiter(label, section_width);
        builder.push_record(delimiter);
        section_rows.push(row);
        row += 1;
        for item in items {
            builder.push_record(columns.iter().map(|column| cell(item, *column)));
            item_rows.push(row);
            row += 1;
        }
        let mut delimiter = vec![String::new(); columns.len()];
        delimiter[0] = section_bottom_delimiter(section_width);
        builder.push_record(delimiter);
        section_rows.push(row);
        row += 1;
    }

    let mut table = builder.build();
    table.with(Style::blank());
    for (index, width) in widths.iter().enumerate() {
        table.with(
            Modify::new(Columns::one(index).intersect(Rows::one(0)))
                .with(Width::wrap(*width).keep_words(true)),
        );
        for range in agenda_item_ranges(&section_rows) {
            table.with(
                Modify::new(Columns::one(index).intersect(Rows::new(range)))
                    .with(Width::wrap(*width).keep_words(true)),
            );
        }
    }
    if table_options.line_sep {
        for item_row in item_rows.into_iter().filter(|row| *row >= 2) {
            table.with(Modify::new(Rows::one(item_row)).with(Border::new().top('─')));
        }
    }
    for section_row in section_rows {
        table.with(Modify::new((section_row, 0)).with(Span::column(columns.len() as isize)));
        table.with(Modify::new(Rows::one(section_row)).with(Padding::zero()));
    }
    println!("{table}");
    Ok(())
}

fn agenda_item_ranges(section_rows: &[usize]) -> Vec<std::ops::Range<usize>> {
    section_rows
        .chunks_exact(2)
        .filter(|pair| pair[0] + 1 < pair[1])
        .map(|pair| pair[0] + 1..pair[1])
        .collect()
}

fn agenda_column_widths(sections: &[(String, Vec<TaskItem>)], columns: &[Column]) -> Vec<usize> {
    let maximums = columns
        .iter()
        .map(|column| {
            sections
                .iter()
                .flat_map(|(_, items)| items)
                .map(|item| get_text_width(&cell(item, *column)))
                .fold(get_text_width(column.name()), usize::max)
        })
        .collect::<Vec<_>>();
    let Some(terminal_width) = terminal_width() else {
        return maximums;
    };
    let fixed = columns
        .iter()
        .zip(&maximums)
        .filter(|(column, _)| column.is_fixed())
        .map(|(_, width)| *width)
        .sum::<usize>();
    let wrapped = columns
        .iter()
        .enumerate()
        .filter(|(_, column)| !column.is_fixed())
        .collect::<Vec<_>>();
    let available = terminal_width.saturating_sub(fixed + table_padding_width(columns.len()));
    if wrapped.is_empty() || available < wrapped.len() * 15 {
        return maximums;
    }

    let total_weight = wrapped
        .iter()
        .map(|(_, column)| column.wrap_weight())
        .sum::<usize>();
    let mut result = maximums.clone();
    let mut allocated = 0;
    for (position, (index, column)) in wrapped.iter().enumerate() {
        let share = if position + 1 == wrapped.len() {
            available.saturating_sub(allocated)
        } else {
            available * column.wrap_weight() / total_weight
        };
        result[*index] = share.max(15);
        allocated += share;
    }
    shrink_to_available(&mut result, &wrapped, available);
    redistribute_unused_width(&mut result, &maximums, &wrapped, available);
    result
}

fn shrink_to_available(widths: &mut [usize], wrapped: &[(usize, &Column)], available: usize) {
    let mut excess = wrapped
        .iter()
        .map(|(index, _)| widths[*index])
        .sum::<usize>()
        .saturating_sub(available);
    while excess > 0 {
        let mut changed = false;
        for (index, _) in wrapped.iter().rev() {
            if widths[*index] > 15 {
                widths[*index] -= 1;
                excess -= 1;
                changed = true;
                if excess == 0 {
                    break;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

fn redistribute_unused_width(
    widths: &mut [usize],
    maximums: &[usize],
    wrapped: &[(usize, &Column)],
    available: usize,
) {
    loop {
        for (index, _) in wrapped {
            widths[*index] = widths[*index].min(maximums[*index]);
        }
        let used = wrapped
            .iter()
            .map(|(index, _)| widths[*index])
            .sum::<usize>();
        let mut leftover = available.saturating_sub(used);
        let expandable = wrapped
            .iter()
            .filter(|(index, _)| widths[*index] < maximums[*index])
            .map(|(index, _)| *index)
            .collect::<Vec<_>>();
        if leftover == 0 || expandable.is_empty() {
            break;
        }
        while leftover > 0 {
            let mut changed = false;
            for index in &expandable {
                if widths[*index] < maximums[*index] {
                    widths[*index] += 1;
                    leftover -= 1;
                    changed = true;
                    if leftover == 0 {
                        break;
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }
}

fn terminal_width() -> Option<usize> {
    std::env::var("COLUMNS")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|width| *width > 0)
        .or_else(|| terminal_size::terminal_size().map(|(width, _)| width.0 as usize))
}

fn table_padding_width(columns: usize) -> usize {
    columns.saturating_sub(1) + 2 * columns
}

fn section_top_delimiter(label: &str, width: usize) -> String {
    let fill = width.saturating_sub(get_text_width(label) + 7).max(1);
    format!("╭─── {} {}╮", label.trim(), "─".repeat(fill))
}

fn section_bottom_delimiter(width: usize) -> String {
    format!("╰{}╯", "─".repeat(width.saturating_sub(2).max(1)))
}
