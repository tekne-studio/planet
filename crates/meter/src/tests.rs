use super::*;
use wasmi::{Engine, Instance, Linker, Store, Val};

struct Ran {
    store: Store<()>,
    instance: Instance,
}

fn open(text: &str) -> Ran {
    let wasm = metered(&wat::parse_str(text).unwrap()).unwrap();
    let engine = Engine::default();
    let module = wasmi::Module::new(&engine, &wasm).unwrap();
    let mut store = Store::new(&engine, ());
    let instance = Linker::new(&engine)
        .instantiate_and_start(&mut store, &module)
        .unwrap();
    Ran { store, instance }
}

impl Ran {
    /// Runs `run` with a number and a budget: its answer, or none for a trap,
    /// and what is left of the budget.
    fn run(&mut self, n: i32, budget: i64) -> (Option<i32>, i64) {
        let left = self.instance.get_global(&self.store, BUDGET).unwrap();
        left.set(&mut self.store, Val::I64(budget)).unwrap();
        let run = self.instance.get_typed_func::<i32, i32>(&self.store, "run");
        let answer = run.unwrap().call(&mut self.store, n).ok();
        (answer, left.get(&self.store).i64().unwrap())
    }
}

/// The sum of 1 to n, by a loop of nine instructions a turn, in a function
/// of two outside it.
const SUM: &str = r#"(module (func (export "run") (param $n i32) (result i32) (local $sum i32)
    (loop $turn
        (local.set $sum (i32.add (local.get $sum) (local.get $n)))
        (br_if $turn (local.tee $n (i32.sub (local.get $n) (i32.const 1)))))
    (local.get $sum)))"#;

#[test]
fn a_call_answers_as_it_did_and_takes_what_it_ran() {
    let mut sum = open(SUM);
    let (ten, left) = sum.run(10, 1000);
    assert_eq!(ten, Some(55));
    let (_, less) = sum.run(11, 1000);
    // Nine a turn: four to add, four to count down, one to go round.
    assert_eq!(left - less, 9 + COUNTING);
    let took = 1000 - left;
    assert_eq!(took, 2 + COUNTING + 10 * (9 + COUNTING));
    // To the last of it, and one short.
    assert_eq!(sum.run(10, took), (Some(55), 0));
    assert_eq!(sum.run(10, took - 1), (None, -1));
}

#[test]
fn nothing_runs_without_a_budget() {
    assert_eq!(open(SUM).run(1, 0).0, None);
}

#[test]
fn a_loop_and_a_recursion_with_no_end_are_stopped() {
    for endless in [
        r#"(module (func (export "run") (param i32) (result i32) (loop $l (br $l)) (unreachable)))"#,
        // By a call in the last place, which keeps no stack to run out of.
        r#"(module (func $f (export "run") (param i32) (result i32)
            (return_call $f (local.get 0))))"#,
    ] {
        let (answer, left) = open(endless).run(0, 100_000);
        assert!(answer.is_none() && left < 0, "{left}");
    }
}

#[test]
fn a_loop_inside_another_is_counted_by_its_own_turns() {
    // n turns of n turns, each of the inner ones five long.
    let mut nested = open(
        r#"(module (func (export "run") (param $n i32) (result i32) (local $i i32) (local $j i32)
            (local.set $i (local.get $n))
            (loop $out
                (local.set $j (local.get $n))
                (loop $in (br_if $in (local.tee $j (i32.sub (local.get $j) (i32.const 1)))))
                (br_if $out (local.tee $i (i32.sub (local.get $i) (i32.const 1)))))
            (i32.const 7)))"#,
    );
    let took = |(answer, left): (Option<i32>, i64)| {
        assert_eq!(answer, Some(7));
        1_000_000 - left
    };
    let (ten, twenty) = (
        took(nested.run(10, 1_000_000)),
        took(nested.run(20, 1_000_000)),
    );
    let all = |n: i64| 4 + COUNTING + n * (8 + COUNTING + n * (5 + COUNTING));
    assert_eq!((ten, twenty), (all(10), all(20)));
}

#[test]
fn moving_memory_takes_by_its_length_and_moves_the_same() {
    let mut moved = open(
        r#"(module (memory 2) (func (export "run") (param $n i32) (result i32)
            (memory.fill (i32.const 8) (i32.const 5) (local.get $n))
            (memory.copy (i32.const 65536) (i32.const 8) (local.get $n))
            (i32.load8_u (i32.sub (i32.add (i32.const 65536) (local.get $n)) (i32.const 1)))))"#,
    );
    let (few, left) = moved.run(8, 100_000);
    let (many, less) = moved.run(8000, 100_000);
    assert_eq!((few, many), (Some(5), Some(5)));
    assert_eq!(left - less, 2 * (1000 - 1));
}

#[test]
fn what_nobody_can_weigh_is_refused() {
    let grown = r#"(module (table 1 funcref) (func (export "run")
        (drop (table.grow (ref.null func) (i32.const 9)))))"#;
    assert!(metered(&wat::parse_str(grown).unwrap()).is_err());
    let twice = metered(&wat::parse_str(SUM).unwrap()).unwrap();
    assert!(metered(&twice).unwrap_err().contains(BUDGET));
}
