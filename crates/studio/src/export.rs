//! Trace file serialization.

use crate::trace::{TraceField, TraceRecord, TraceSettings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Json,
    Csv,
    Text,
}

impl ExportFormat {
    pub const fn label(self) -> &'static str {
        match self {
            ExportFormat::Json => "JSON",
            ExportFormat::Csv => "CSV",
            ExportFormat::Text => "TEXT",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            ExportFormat::Json => "json",
            ExportFormat::Csv => "csv",
            ExportFormat::Text => "txt",
        }
    }
}

pub fn write_trace(settings: &TraceSettings, records: &[TraceRecord]) -> Result<String, String> {
    let fields: Vec<TraceField> = settings.fields.clone();

    if fields.is_empty() {
        return Err("select at least one trace field".to_string());
    }

    match settings.format {
        ExportFormat::Json => write_json(&fields, records),
        ExportFormat::Csv => Ok(write_delimited(&fields, records, ",")),
        ExportFormat::Text => {
            let separator = normalize_separator(&settings.separator);
            Ok(write_delimited(&fields, records, &separator))
        }
    }
}

fn write_json(fields: &[TraceField], records: &[TraceRecord]) -> Result<String, String> {
    let mut output = Vec::with_capacity(records.len());
    for record in records {
        let mut object = serde_json::Map::new();
        for field in fields {
            object.insert(field.key().to_string(), json_value(*field, record));
        }
        output.push(serde_json::Value::Object(object));
    }
    let mut text = serde_json::to_string_pretty(&output)
        .map_err(|error| format!("could not serialize JSON: {error}"))?;
    text.push('\n');
    Ok(text)
}

fn json_value(field: TraceField, record: &TraceRecord) -> serde_json::Value {
    use serde_json::Value;
    match field {
        TraceField::Line => record.line.map_or(Value::Null, Value::from),
        TraceField::Address => Value::from(format!("{:04X}", record.address)),
        TraceField::Bytes => Value::from(hex_bytes(&record.bytes)),
        TraceField::Source => Value::from(record.source.clone()),
        TraceField::A => Value::from(format!("{:02X}", record.a)),
        TraceField::X => Value::from(format!("{:02X}", record.x)),
        TraceField::Y => Value::from(format!("{:02X}", record.y)),
        TraceField::Sp => Value::from(format!("{:04X}", 0x0100 + record.sp as u16)),
        TraceField::P => Value::from(format!("{:02X}", record.p)),
        TraceField::Flags => Value::from(record.flags.clone()),
        TraceField::Cycles => Value::from(record.cycles),
        TraceField::InstructionCycles => Value::from(record.instruction_cycles),
    }
}

fn write_delimited(fields: &[TraceField], records: &[TraceRecord], separator: &str) -> String {
    let mut output = String::new();
    output.push_str(
        &fields
            .iter()
            .map(|field| quote_field(field.label(), separator))
            .collect::<Vec<_>>()
            .join(separator),
    );
    output.push('\n');

    for record in records {
        output.push_str(
            &fields
                .iter()
                .map(|field| quote_field(&text_value(*field, record), separator))
                .collect::<Vec<_>>()
                .join(separator),
        );
        output.push('\n');
    }
    output
}

fn text_value(field: TraceField, record: &TraceRecord) -> String {
    match field {
        TraceField::Line => record
            .line
            .map_or_else(String::new, |line| line.to_string()),
        TraceField::Address => format!("{:04X}", record.address),
        TraceField::Bytes => hex_bytes(&record.bytes),
        TraceField::Source => record.source.clone(),
        TraceField::A => format!("{:02X}", record.a),
        TraceField::X => format!("{:02X}", record.x),
        TraceField::Y => format!("{:02X}", record.y),
        TraceField::Sp => format!("{:04X}", 0x0100 + record.sp as u16),
        TraceField::P => format!("{:02X}", record.p),
        TraceField::Flags => record.flags.clone(),
        TraceField::Cycles => record.cycles.to_string(),
        TraceField::InstructionCycles => record.instruction_cycles.to_string(),
    }
}

fn hex_bytes(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn quote_field(value: &str, separator: &str) -> String {
    let needs_quotes = value.contains(separator)
        || value.contains('"')
        || value.contains('\n')
        || value.contains('\r');
    if needs_quotes {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

pub fn normalize_separator(separator: &str) -> String {
    let separator = if separator.is_empty() {
        "\\t"
    } else {
        separator
    };
    let mut result = String::new();
    let mut characters = separator.chars();
    while let Some(character) = characters.next() {
        if character == '\\' {
            match characters.next() {
                Some('t') => result.push('\t'),
                Some('n') => result.push('\n'),
                Some('r') => result.push('\r'),
                Some('\\') => result.push('\\'),
                Some(other) => {
                    result.push('\\');
                    result.push(other);
                }
                None => result.push('\\'),
            }
        } else {
            result.push(character);
        }
    }
    if result.is_empty() {
        "\t".to_string()
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::{TraceField, TraceTiming};

    fn record() -> TraceRecord {
        TraceRecord {
            line: Some(3),
            address: 0x0600,
            bytes: vec![0xA9, 0x01],
            source: "lda #1, \"quoted\"".to_string(),
            a: 0,
            x: 1,
            y: 2,
            sp: 0xFD,
            p: 0x24,
            flags: "nv-bdIzc".to_string(),
            cycles: 7,
            instruction_cycles: 2,
        }
    }

    fn settings(format: ExportFormat) -> TraceSettings {
        TraceSettings {
            format,
            fields: vec![
                TraceField::Address,
                TraceField::A,
                TraceField::Source,
                TraceField::Cycles,
            ],
            separator: "\t".to_string(),
            all_instructions: false,
            timing: TraceTiming::Before,
        }
    }

    #[test]
    fn json_contains_only_selected_fields() {
        let text = write_trace(&settings(ExportFormat::Json), &[record()]).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let object = value[0].as_object().unwrap();
        assert_eq!(object.len(), 4);
        assert_eq!(object["address"], "0600");
        assert_eq!(object["a"], "00");
        assert_eq!(object["cycles"], 7);
        assert!(!object.contains_key("x"));
    }

    #[test]
    fn csv_quotes_separator_and_quotes() {
        let text = write_trace(&settings(ExportFormat::Csv), &[record()]).unwrap();
        assert!(text.starts_with("PC,A,SOURCE,CYCLES\n"));
        assert!(text.contains("\"lda #1, \"\"quoted\"\"\""));
    }

    #[test]
    fn custom_separator_and_tab_escape() {
        let mut settings = settings(ExportFormat::Text);
        settings.separator = "\\t".to_string();
        let text = write_trace(&settings, &[record()]).unwrap();
        assert!(text.contains("0600\t00\t\"lda #1, \"\"quoted\"\"\"\t"));

        settings.separator = "|".to_string();
        let text = write_trace(&settings, &[record()]).unwrap();
        assert!(text.contains("0600|00|\"lda #1, \"\"quoted\"\"\"|"));
    }

    #[test]
    fn columns_follow_selected_order() {
        let mut settings = settings(ExportFormat::Csv);
        settings.fields = vec![TraceField::Source, TraceField::Address, TraceField::A];
        let text = write_trace(&settings, &[record()]).unwrap();
        assert!(text.starts_with("SOURCE,PC,A\n"));
        assert!(text.contains("\"lda #1, \"\"quoted\"\"\",0600,00"));
    }

    #[test]
    fn sp_is_exported_as_a_two_byte_stack_address() {
        let mut settings = settings(ExportFormat::Csv);
        settings.fields = vec![TraceField::Address, TraceField::Sp];
        let text = write_trace(&settings, &[record()]).unwrap();
        assert_eq!(text, "PC,SP\n0600,01FD\n");
    }

    #[test]
    fn json_preserves_column_order() {
        let mut settings = settings(ExportFormat::Json);
        settings.fields = vec![TraceField::Source, TraceField::Address, TraceField::A];
        let text = write_trace(&settings, &[record()]).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let keys: Vec<&str> = value[0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, vec!["source", "address", "a"]);
    }

    #[test]
    fn empty_trace_still_has_header() {
        let text = write_trace(&settings(ExportFormat::Csv), &[]).unwrap();
        assert_eq!(text, "PC,A,SOURCE,CYCLES\n");
    }

    #[test]
    fn normalizes_common_escapes() {
        assert_eq!(normalize_separator("\\t"), "\t");
        assert_eq!(normalize_separator("\\n"), "\n");
        assert_eq!(normalize_separator("|"), "|");
        assert_eq!(normalize_separator(""), "\t");
    }
}
