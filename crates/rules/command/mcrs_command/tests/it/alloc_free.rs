use crate::{Builder, OPEN, argument_of, executable_literal, suggest_type};
use mcrs_command::{Chain, Executor, Failure, Limits, ParseScratch, SourceLists, execute};
use mcrs_command_graph::{ForkMode, NodeId};
use mcrs_command_reader::{Argument, BoolArgument, IntegerArgument, Reader, StringArgument};
use mcrs_command_syntax::{SuggestionList, starts_with_ignore_case};
use mcrs_test_alloc::{CountingAllocator, allocations};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

#[derive(Default)]
struct Count {
    modified: usize,
    ran: usize,
}

impl Executor<u32, u32> for Count {
    type Error = ();

    fn modify(&mut self, _: usize, _: &u32, source: &u32, out: &mut Vec<u32>) -> Result<(), ()> {
        self.modified += 1;
        out.extend([source * 2, source * 2 + 1]);
        Ok(())
    }

    fn run(&mut self, _: usize, _: &u32, source: &u32) -> Result<i32, ()> {
        self.ran += 1;
        Ok(*source as i32)
    }

    fn report(&mut self, _: Failure<()>) {}
}

#[test]
fn a_warm_parse_run_and_suggestion_pass_allocate_nothing() {
    let mut b = Builder::new();
    let root = executable_literal(&mut b, NodeId::ROOT, "cmd");
    let n = b.argument(root, "n", IntegerArgument::ANY, OPEN).unwrap();
    b.executes(n.node(), 0).unwrap();
    let flag = b.argument(n.node(), "flag", BoolArgument, OPEN).unwrap();
    b.executes(flag.node(), 0).unwrap();
    let word = b
        .argument(root, "word", StringArgument::Phrase, OPEN)
        .unwrap();
    b.executes(word.node(), 0).unwrap();
    let alias = b.literal(NodeId::ROOT, "c", OPEN).unwrap();
    b.redirect(alias, root, None).unwrap();
    let fork = b.literal(NodeId::ROOT, "f", OPEN).unwrap();
    b.redirect(fork, NodeId::ROOT, Some((1, ForkMode::Fork)))
        .unwrap();
    let graph = b.freeze(&[]).unwrap();

    let inputs = [
        "c 12 t",
        "cmd 12 true",
        "cmd \"a b\"",
        "cmd x y",
        "c c",
        "f f c 7",
        "cm",
        "cmd 12 ",
    ];
    let mut scratch = ParseScratch::default();
    let mut out = Vec::new();
    let mut chain = Chain::default();
    let mut lists = SourceLists::default();
    let mut count = Count::default();
    let mut values = 0;
    let mut run = |scratch: &mut ParseScratch<_>,
                   out: &mut Vec<_>,
                   chain: &mut Chain<u32>,
                   lists: &mut SourceLists<u32>,
                   suggested: &mut usize| {
        for input in inputs {
            let parse = scratch.parse(&graph, input, 0, &mut 0u8);
            let checked = std::hint::black_box(parse.command(&graph));
            if checked.is_ok() {
                chain.copy_from(&graph, &parse);
                let stages = chain.stages();
                std::hint::black_box(execute(stages, 1, Limits::default(), &mut count, lists));
                if let Some(span) = chain.last_in_pass(stages.len() - 1, n.node()) {
                    values += 1;
                    let mut reader = Reader::at(input, span.start);
                    let argument = argument_of(&graph, n);
                    std::hint::black_box(
                        argument.map(|argument| argument.parse(&mut reader, &0u8)),
                    );
                }
            }
            out.clear();
            parse.suggest(&graph, &0u8, starts_with_ignore_case, out, suggest_type);
            *suggested += out.len();
            let list = SuggestionList::build(input, out);
            std::hint::black_box(list);
        }
    };
    let mut warm_suggested = 0;
    let mut measured_suggested = 0;
    run(
        &mut scratch,
        &mut out,
        &mut chain,
        &mut lists,
        &mut warm_suggested,
    );
    let before = allocations();
    run(
        &mut scratch,
        &mut out,
        &mut chain,
        &mut lists,
        &mut measured_suggested,
    );
    assert_eq!(allocations() - before, 0);
    assert!(warm_suggested > 0, "the passes build suggestions");
    assert_eq!(measured_suggested, warm_suggested);
    assert_eq!((count.modified, count.ran, values), (2 * 3, 2 * 7, 2 * 2));
}
