fn main() -> noargs::Result<()> {
    let mut args = noargs::raw_args();
    args.metadata_mut().app_name = env!("CARGO_PKG_NAME");
    args.metadata_mut().app_description = env!("CARGO_PKG_DESCRIPTION");

    if noargs::VERSION_FLAG.take(&mut args).is_present() {
        println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    noargs::HELP_FLAG.take_help(&mut args);

    let hide_legend = noargs::flag("hide-legend")
        .doc("Start with the key legend hidden")
        .env("MAMEDIFF_HIDE_LEGEND")
        .take(&mut args)
        .is_present();

    if let Some(help) = args.finish()? {
        print!("{help}");
        return Ok(());
    }

    // What `git` writes is what this program reads, so a variable that picks
    // the diff is not left in the environment for a diagnostic written by
    // mamediff to read on its way out.
    // SAFETY: nothing else in this process reads the environment once the
    // arguments are parsed.
    unsafe {
        std::env::remove_var("GIT_EXTERNAL_DIFF");
    }

    if !mamediff::git::is_available() {
        eprintln!("error: no `git` command found, or not a Git directory");
        std::process::exit(1);
    };

    // `noargs` errors are what this function may return, so the one error type
    // mamediff defines is printed and given an exit status here rather than
    // widened: this is the only place that leaves the library.
    let result = mamediff::app::App::new(hide_legend).and_then(|app| app.run());
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
    Ok(())
}
