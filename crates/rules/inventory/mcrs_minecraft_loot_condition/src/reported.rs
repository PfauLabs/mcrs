use crate::bake_report::BakeReport;

#[derive(Debug, Clone, PartialEq)]
pub struct Reported<T> {
    pub value: T,
    pub report: BakeReport,
}
