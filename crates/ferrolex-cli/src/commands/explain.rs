//! `ferrolex explain`

use ferrolex_hunspell::{AcceptedPiece, AffixKind, Derivation, Explanation, Rejection};

use crate::args::ExplainCommand;
use crate::error::CliError;
use crate::output::{RunOutcome, print_line};
use crate::sources::load_hunspell_dictionary;

pub(crate) fn explain(command: &ExplainCommand) -> Result<RunOutcome, CliError> {
    let dictionary = load_hunspell_dictionary(&command.hunspell_affix_path, command.tolerant)?;
    print_line(render_explanation(&dictionary.explain(&command.word)))?;
    Ok(RunOutcome::Success)
}

pub(crate) fn render_explanation(explanation: &Explanation) -> String {
    let lines = match explanation {
        Explanation::Accepted(pieces) => {
            let mut lines = vec!["status: accepted".to_owned()];
            for piece in pieces {
                render_piece(&mut lines, piece);
            }
            lines
        }
        Explanation::Rejected(rejection) => vec![
            "status: rejected".to_owned(),
            format!("reason: {}", rejection_label(rejection)),
        ],
        _ => vec!["status: unknown".to_owned()],
    };
    lines.join("\n")
}

fn render_piece(lines: &mut Vec<String>, piece: &AcceptedPiece) {
    match piece {
        AcceptedPiece::Number(number) => lines.push(format!("number: {number}")),
        AcceptedPiece::Word(derivation) => {
            lines.push(format!("word: {}", derivation.word));
            render_derivation(lines, derivation);
        }
        AcceptedPiece::Compound(parts) => {
            let words: Vec<_> = parts.iter().map(|part| part.word.as_str()).collect();
            lines.push(format!("compound: {}", words.join(" + ")));
            for part in parts {
                lines.push(format!("part: {}", part.word));
                render_derivation(lines, part);
            }
        }
        _ => {}
    }
}

fn render_derivation(lines: &mut Vec<String>, derivation: &Derivation) {
    lines.push(format!("  stem: {}", derivation.stem));
    for affix in &derivation.affixes {
        let kind = match affix.kind {
            AffixKind::Prefix => "prefix",
            AffixKind::Suffix => "suffix",
        };
        lines.push(format!(
            "  {kind}: flag={} strip={:?} add={:?}",
            affix.flag, affix.strip, affix.add
        ));
    }
}

fn rejection_label(rejection: &Rejection) -> String {
    match rejection {
        Rejection::Forbidden { stem } => format!("the dictionary forbids it ({stem})"),
        Rejection::OnlyInCompound { stem } => format!("only allowed in compounds ({stem})"),
        Rejection::NeedsAffix { stem } => format!("needs an affix ({stem})"),
        Rejection::NotFound => "not found".to_owned(),
        _ => "unknown".to_owned(),
    }
}
