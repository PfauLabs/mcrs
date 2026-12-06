use crate::condition_problem::ConditionProblem;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BakeReport {
    pub problems: Vec<ConditionProblem>,
    pub longest_chain: usize,
}
