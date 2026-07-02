/// Minimal box-drawing table renderer (ccusage-style output).
pub struct Table {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Table {
    pub fn new<S: Into<String>>(headers: impl IntoIterator<Item = S>) -> Self {
        Self {
            headers: headers.into_iter().map(Into::into).collect(),
            rows: Vec::new(),
        }
    }

    pub fn add_row<S: Into<String>>(&mut self, row: impl IntoIterator<Item = S>) {
        let row: Vec<String> = row.into_iter().map(Into::into).collect();
        debug_assert_eq!(row.len(), self.headers.len(), "row/header length mismatch");
        self.rows.push(row);
    }

    pub fn render(&self) -> String {
        let widths = self.column_widths();
        let mut lines = Vec::new();

        lines.push(border(&widths, "┌", "┬", "┐"));
        lines.push(content(&self.headers, &widths));
        for row in &self.rows {
            lines.push(border(&widths, "├", "┼", "┤"));
            lines.push(content(row, &widths));
        }
        lines.push(border(&widths, "└", "┴", "┘"));
        lines.join("\n")
    }

    fn column_widths(&self) -> Vec<usize> {
        let mut widths: Vec<usize> = self.headers.iter().map(|h| h.chars().count()).collect();
        for row in &self.rows {
            for (index, cell) in row.iter().enumerate() {
                if let Some(width) = widths.get_mut(index) {
                    *width = (*width).max(cell.chars().count());
                }
            }
        }
        widths
    }
}

fn border(widths: &[usize], left: &str, middle: &str, right: &str) -> String {
    let segments: Vec<String> = widths.iter().map(|w| "─".repeat(w + 2)).collect();
    format!("{left}{}{right}", segments.join(middle))
}

fn content(cells: &[String], widths: &[usize]) -> String {
    let padded: Vec<String> = widths
        .iter()
        .enumerate()
        .map(|(index, width)| {
            let cell = cells.get(index).map(String::as_str).unwrap_or("");
            let padding = " ".repeat(width - cell.chars().count().min(*width));
            format!(" {cell}{padding} ")
        })
        .collect();
    format!("│{}│", padded.join("│"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_headers_rows_and_borders() {
        let mut table = Table::new(["ID", "NAME"]);
        table.add_row(["1", "photo.jpg"]);
        table.add_row(["img-22", "a"]);

        let expected = "\
┌────────┬───────────┐
│ ID     │ NAME      │
├────────┼───────────┤
│ 1      │ photo.jpg │
├────────┼───────────┤
│ img-22 │ a         │
└────────┴───────────┘";
        assert_eq!(table.render(), expected);
    }

    #[test]
    fn column_width_follows_the_widest_cell() {
        let mut table = Table::new(["H"]);
        table.add_row(["wide-cell-value"]);

        let rendered = table.render();
        let first_line = rendered.lines().next().unwrap();
        assert_eq!(first_line.chars().count(), "wide-cell-value".len() + 4);
    }

    #[test]
    fn renders_empty_table_without_panicking() {
        let table = Table::new(["ID", "NAME"]);
        let rendered = table.render();
        assert!(rendered.contains("│ ID"));
        assert!(rendered.starts_with('┌'));
        assert!(rendered.ends_with('┘'));
    }
}
