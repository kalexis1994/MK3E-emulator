mod command_line;
mod interface;
mod output_files;
mod panel_replay;

fn main() -> anyhow::Result<()> {
    command_line::run()
}
