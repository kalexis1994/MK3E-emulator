use super::*;

#[test]
fn no_interrupted_prefix_can_reuse_a_complete_record() -> Result<()> {
    let state = Handoff::default();
    let full = run_to(state, true, ENTRY_COMMITTED)?;
    record::verify(&full, state)?;
    for &pc in &full.get_data().instructions {
        let partial = run_to(state, true, pc)?;
        assert_ne!(record::classify(&partial, state)?, "committed", "{pc:#x}");
    }
    Ok(())
}

#[test]
fn final_bytes_do_not_substitute_for_the_store_sequence() -> Result<()> {
    let state = Handoff::default();
    let mut cpu = run_to(state, true, ENTRY_COMMITTED)?;
    cpu.get_data_mut().writes.swap(2, 3);
    assert!(record::verify(&cpu, state).is_err());
    Ok(())
}

#[test]
fn both_terminal_loops_are_quiet_and_distinct() -> Result<()> {
    assert_ne!(ENTRY_COMMITTED, UNEXPECTED_INTERRUPT);
    for pc in [ENTRY_COMMITTED, UNEXPECTED_INTERRUPT] {
        let mut cpu = machine::prepare(PROBE, Handoff::default())?;
        cpu.emu_start(pc | 1, 0, 500_000, 16)?;
        assert_eq!(cpu.get_data().instructions, [pc; 16]);
        assert!(cpu.get_data().writes.is_empty());
        assert!(cpu.get_data().reads.is_empty());
    }
    Ok(())
}
