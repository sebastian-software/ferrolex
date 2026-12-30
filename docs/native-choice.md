# First suggestions from German and Italian bundles

A full de_DE or it_IT bundle now ranks the first 24 suggestions as a group
after the existing error model. A matching v2 model and validated pair table
are required. If the context model finds a known pair for any candidate, it
keeps control. Otherwise the highest scoring candidate moves to the front.
Ties keep the earlier candidate. All other candidates keep their relative
order. Cached and fresh searches use the same decision before truncation.

This changes suggestion order only. It leaves spelling acceptance, plain
dictionaries, compatibility mode and other locales alone. There is no new
switch, model download or Python dependency.

## What the model learns

The [corpus experiment](form-ranking.md) can draw on other documents from
the same domain. Ordinary requests have no such collection. The runtime
model uses the existing shortlist, position, case, length, prefix, suffix,
bundle frequency and optimal string alignment distances before and after
removing combining marks. It does not run the experimental second search
or ship domain text. The 21 weights come from fitting one conditional
softmax per training example, with L2 regularization and 300 AdaGrad steps.
Training skips groups without a choice or without a matching target.

Training used 984 German and 1,100 Italian input pairs from
[MERLIN v1.2](https://hdl.handle.net/20.500.12124/59), Wisniewski et al.
(2014), [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
We converted aligned errors to grouped numerical features. Frequency counts
come from [Tatoeba contributors](https://tatoeba.org/en/downloads),
[CC BY 2.0 FR](https://creativecommons.org/licenses/by/2.0/fr/).
The bundle tables retain their source and contributor notices.

## Replay through the dictionary API

We compared complete, untimed suggestions without neighbors against
c36c87a on the [external reserve](external-reserve.md). The four accepted
German inputs count as misses on both sides. Each match requires exact case.

| Locale | Inputs | Previous first hits | New first hits | Won | Lost |
| --- | ---: | ---: | ---: | ---: | ---: |
| de_DE | 5,273 | 3,443 | 3,448 | 7 | 2 |
| it_IT | 549 | 415 | 417 | 2 | 0 |

An initial model with a one-point margin and no accent folding tied the
baseline. We inspected that result before revising the features and using
the highest score directly. Treat the small gains as development evidence.
They do not establish an improvement on new text or with a time limit.

## Reproduce from prepared inputs

Use the [prepared reserve](external-reserve.md#reproduce). Put the two
affix and dictionary pairs, frequency tables and v2 error files in a clean
directory named base. Put copies plus the matching pair files in full.
Without neighbors, omitting pair files reproduces the previous ordering
for these bundles. We checked every replay row against the previous build.
The trainer and replay use Rust. The [input preparation](ranking-workflow.md) also
runs in Rust.

```bash
root=target/frozen-study
cargo build --release -p ferrolex-hunspell --example bundle_replay
replay=target/release/examples/bundle_replay
for locale in de_DE it_IT; do
  for dir in "$root" "$root/first-holdout" "$root/inflection"; do
    f="$dir/core/input/$locale"
    if test -f "$f.cases"; then
      paste "$f.sources" "$f.cases" | awk -F '\t' '$1!="github"{print $2 "\t" $3}'
    fi
  done | "$replay" "base/$locale.aff" >"base/$locale.train"
  for bundle in base full; do
    cut -f1,2 "$root/reserve-run/core/input/$locale.cases" |
      "$replay" "$bundle/$locale.aff" >"$bundle/$locale.out"
  done
  cut -f3 "base/$locale.out" | paste - "full/$locale.out" |
    awk -F '\t' '{a+=($1==$3); b+=($4==$3)} END {print NR,a,b}'
done
CHOICE_DATA="$PWD/base" cargo test -p ferrolex-hunspell --lib fit_choice -- --ignored --nocapture
```
