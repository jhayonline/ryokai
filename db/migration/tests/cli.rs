use clap::Parser;
use ryokai_migration::cli::{Cli, Command};

#[test]
fn up_and_status_are_the_only_commands() {
    unsafe {
        std::env::remove_var("DATABASE_URL_OWNER");
        std::env::remove_var("DATABASE_URL");
    }

    let up = Cli::try_parse_from(["ryokai-migration", "up"])
        .expect("up should parse without a database URL");
    assert!(matches!(up.command, Command::Up));

    let status = Cli::try_parse_from(["ryokai-migration", "status"])
        .expect("status should parse without a database URL");
    assert!(matches!(status.command, Command::Status));

    for destructive_command in ["down", "fresh", "refresh", "reset"] {
        assert!(
            Cli::try_parse_from(["ryokai-migration", destructive_command]).is_err(),
            "{destructive_command} must not be accepted"
        );
    }
}
