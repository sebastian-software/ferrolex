//! Combines a Hunspell dictionary with a user dictionary and a project word list.

use std::error::Error;

use ferrolex::{
    Checker, Dictionary, Normalization, SuggestOptions, Suggester, UserDictionary, WordList, import,
};

fn main() -> Result<(), Box<dyn Error>> {
    let hunspell = import(b"SET UTF-8\n", b"1\nferrolex\n")?;
    let user = UserDictionary::from_text(Normalization::Nfc, "workspace-term\n")?;
    let project = WordList::new(["project-term"])?;
    let checker = Checker::builder()
        .dictionary(hunspell)
        .dictionary(user)
        .dictionary(project)
        .build();

    assert!(checker.contains("ferrolex"));
    assert!(checker.contains("workspace-term"));
    assert!(checker.contains("project-term"));
    let suggester = Suggester::new(&checker, SuggestOptions::default());
    println!("suggestions: {:?}", suggester.suggest("ferolex").words);
    println!("suggestions: {:?}", suggester.suggest("project-trem").words);
    Ok(())
}
