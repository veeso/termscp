use tuirealm::props::{AttrValue, Attribute, Color, SpanStatic, TableBuilder};
use tuirealm::ratatui::style::Stylize;

use super::super::{FileTransferActivity, Id, LogLevel, LogRecord, ui_result};

const LOG_CAPACITY: usize = 256;

impl FileTransferActivity {
    /// Add message to log events
    pub(in crate::ui::activities::filetransfer) fn log(&mut self, level: LogLevel, msg: String) {
        // Log to file
        match level {
            LogLevel::Error => error!("{}", msg),
            LogLevel::Info => info!("{}", msg),
            LogLevel::Warn => warn!("{}", msg),
        }
        // Create log record
        let record: LogRecord = LogRecord::new(level, msg);
        //Check if history overflows the size
        if self.log_records.len() + 1 > LOG_CAPACITY {
            self.log_records.pop_back(); // Start cleaning events from back
        }
        // Eventually push front the new record
        self.log_records.push_front(record);
        // Update log
        self.update_logbox();
        // flag redraw
        self.redraw = true;
    }

    /// Add message to log events and also display it as an alert
    pub(in crate::ui::activities::filetransfer) fn log_and_alert(
        &mut self,
        level: LogLevel,
        msg: String,
    ) {
        self.mount_error(msg.as_str());
        self.log(level, msg);
        // Update log
        self.update_logbox();
    }

    /// Update log box
    pub(in crate::ui::activities::filetransfer) fn update_logbox(&mut self) {
        let mut table: TableBuilder = TableBuilder::default();
        for (idx, record) in self.log_records.iter().enumerate() {
            // Add row if not first row
            if idx > 0 {
                table.add_row();
            }
            let fg = match record.level {
                LogLevel::Error => Color::Red,
                LogLevel::Warn => Color::Yellow,
                LogLevel::Info => Color::Green,
            };
            let level_label = match record.level {
                LogLevel::Error => "ERROR",
                LogLevel::Warn => "WARN",
                LogLevel::Info => "INFO",
            };
            table
                .add_col(SpanStatic::from(record.fmt_time()))
                .add_col(SpanStatic::from(" ["))
                .add_col(SpanStatic::raw(format!("{level_label:5}")).fg(fg))
                .add_col(SpanStatic::from("]: "))
                .add_col(SpanStatic::from(record.msg.clone()));
        }
        ui_result(self.app.attr(
            &Id::Log,
            Attribute::Content,
            AttrValue::Table(table.build()),
        ));
    }
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;
    use jiff::tz::{self, TimeZone};
    use pretty_assertions::assert_eq;

    use super::{LogLevel, LogRecord};

    #[test]
    fn test_log_record_fmt_time() {
        let ts = Timestamp::from_second(1_614_834_367).unwrap();
        let utc = LogRecord {
            time: ts.to_zoned_datetime(TimeZone::UTC),
            level: LogLevel::Info,
            msg: String::new(),
        };
        assert_eq!(utc.fmt_time(), "2021-03-04T05:06:07+00:00");
        let cet = LogRecord {
            time: ts.to_zoned_datetime(TimeZone::fixed(tz::offset(1))),
            level: LogLevel::Info,
            msg: String::new(),
        };
        assert_eq!(cet.fmt_time(), "2021-03-04T06:06:07+01:00");
    }
}
