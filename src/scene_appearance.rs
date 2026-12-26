//! The design sample can be drawn with a different appearance for comparison.

use alfonso_core::appearance::{Accent, Appearance, Theme};

fn choice<T>(
    args: &[String],
    flag: &str,
    from_word: fn(&str) -> Option<T>,
    error: &'static str,
) -> Result<Option<T>, &'static str> {
    let Some(at) = args.iter().position(|arg| arg == flag) else {
        return Ok(None);
    };
    let value = args
        .get(at + 1)
        .and_then(|word| from_word(word))
        .ok_or(error)?;
    if args.iter().any(|arg| arg == "--sample") {
        Ok(Some(value))
    } else {
        alfonso_core::log_line!("{flag} is ignored without --sample");
        Ok(None)
    }
}

pub(super) fn from_args(args: &[String]) -> Result<Appearance, &'static str> {
    Ok(Appearance {
        accent: choice(
            args,
            "--accent",
            Accent::from_word,
            "--accent expects ink, blue or violet.",
        )?
        .unwrap_or_default(),
        theme: choice(
            args,
            "--sample-theme",
            Theme::from_word,
            "--sample-theme expects light, warm or dark.",
        )?
        .unwrap_or_default(),
        ..Appearance::default()
    })
}

pub(super) fn print_usage_with_runes_help() {
    // Rune prints its own options and exits on --help inside extra_args.
    if std::env::args_os().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "Alfonso options:\n  --sample             Draw the design sample without connecting\n  --accent ink|blue|violet  Override the accent with --sample\n  --sample-theme light|warm|dark  Override the theme with --sample\n"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Appearance, &'static str> {
        from_args(&args.iter().map(ToString::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn accent_argument_applies_only_to_the_sample() {
        assert_eq!(parse(&["--accent", "violet"]), Ok(Appearance::default()));
        assert_eq!(
            parse(&["--sample", "--accent", "violet"]),
            Ok(Appearance {
                accent: Accent::Violet,
                ..Appearance::default()
            })
        );
        assert!(parse(&["--sample", "--accent", "teal"]).is_err());
        assert!(parse(&["--accent"]).is_err());
    }

    #[test]
    fn theme_argument_applies_only_to_the_sample() {
        assert_eq!(
            parse(&["--sample-theme", "warm"]),
            Ok(Appearance::default())
        );
        assert_eq!(
            parse(&["--sample", "--sample-theme", "warm", "--accent", "blue"]),
            Ok(Appearance {
                theme: Theme::Warm,
                accent: Accent::Blue,
                ..Appearance::default()
            })
        );
        assert!(parse(&["--sample", "--sample-theme", "dusk"]).is_err());
        assert!(parse(&["--sample-theme"]).is_err());
    }
}
