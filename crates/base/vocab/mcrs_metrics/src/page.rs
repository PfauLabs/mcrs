use alloc::string::String;
use core::fmt::{Display, Write};
use core::mem;

use crate::histogram::Histogram;
use crate::tally::{Label, Tally};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct Page {
    text: String,
}

pub struct Family<'a> {
    text: &'a mut String,
    name: &'a str,
}

impl Page {
    pub fn counter<'a>(&'a mut self, name: &'a str, help: &str) -> Family<'a> {
        self.family(name, "counter", help)
    }

    pub fn gauge<'a>(&'a mut self, name: &'a str, help: &str) -> Family<'a> {
        self.family(name, "gauge", help)
    }

    pub fn histogram<'a>(&'a mut self, name: &'a str, help: &str) -> Family<'a> {
        self.family(name, "histogram", help)
    }

    fn family<'a>(&'a mut self, name: &'a str, kind: &str, help: &str) -> Family<'a> {
        let _ = write!(self.text, "# HELP {name} ");
        for character in help.chars() {
            push_escaped(&mut self.text, character);
        }
        let _ = writeln!(self.text, "\n# TYPE {name} {kind}");
        Family {
            text: &mut self.text,
            name,
        }
    }

    pub fn finish_into(&mut self, text: &mut String) {
        mem::swap(&mut self.text, text);
        self.text.clear();
    }
}

impl Family<'_> {
    pub fn value(&mut self, value: impl Display) {
        self.sample(&[], value);
    }

    pub fn sample(&mut self, labels: &[(&str, &str)], value: impl Display) {
        self.line("", labels, None, value);
    }

    pub fn tally<L: Label<N>, const N: usize>(&mut self, label: &str, tally: &Tally<L, N>) {
        for (counted, count) in tally.iter() {
            self.sample(&[(label, counted.name())], count);
        }
    }

    pub fn buckets<const N: usize>(&mut self, labels: &[(&str, &str)], histogram: &Histogram<N>) {
        for (bound, count) in histogram
            .cumulative()
            .filter(|(bound, _)| bound.is_finite())
        {
            self.line("_bucket", labels, Some(bound), count);
        }
        self.line("_bucket", labels, Some(f64::INFINITY), histogram.count());
        self.line("_sum", labels, None, histogram.sum());
        self.line("_count", labels, None, histogram.count());
    }

    fn line(
        &mut self,
        suffix: &str,
        labels: &[(&str, &str)],
        bound: Option<f64>,
        value: impl Display,
    ) {
        let _ = write!(self.text, "{}{suffix}", self.name);
        let mut separator = '{';
        for (name, value) in labels {
            let _ = write!(self.text, "{separator}{name}=\"");
            for character in value.chars() {
                match character {
                    '"' => self.text.push_str("\\\""),
                    other => push_escaped(self.text, other),
                }
            }
            self.text.push('"');
            separator = ',';
        }
        if let Some(bound) = bound {
            let _ = if bound.is_infinite() {
                write!(self.text, "{separator}le=\"+Inf\"")
            } else {
                write!(self.text, "{separator}le=\"{bound}\"")
            };
            separator = ',';
        }
        if separator == ',' {
            self.text.push('}');
        }
        let _ = writeln!(self.text, " {value}");
    }
}

fn push_escaped(text: &mut String, character: char) {
    match character {
        '\\' => text.push_str("\\\\"),
        '\n' => text.push_str("\\n"),
        other => text.push(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_holds_escaped_labels_and_cumulative_buckets() {
        let mut page = Page::default();
        page.gauge("players", "Players")
            .sample(&[("world", "a\"b\\c\nd")], 3);
        let mut ticks = Histogram::new([0.05, 0.1]);
        for seconds in [0.05, 0.075, 4.0] {
            ticks.observe(seconds);
        }
        page.histogram("tick_seconds", "Ticks")
            .buckets(&[("world", "w")], &ticks);
        let mut text = String::from("an older page");
        page.finish_into(&mut text);
        assert_eq!(
            text,
            r#"# HELP players Players
# TYPE players gauge
players{world="a\"b\\c\nd"} 3
# HELP tick_seconds Ticks
# TYPE tick_seconds histogram
tick_seconds_bucket{world="w",le="0.05"} 1
tick_seconds_bucket{world="w",le="0.1"} 2
tick_seconds_bucket{world="w",le="+Inf"} 3
tick_seconds_sum{world="w"} 4.125
tick_seconds_count{world="w"} 3
"#
        );
        page.finish_into(&mut text);
        assert_eq!(text, "");
    }
}
