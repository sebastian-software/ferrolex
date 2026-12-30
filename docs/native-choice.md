# Choosing the first suggestion as a group

German and Italian bundles briefly had a second model that could move
another word to the front of the list. We removed it before a release
because it lost more correct first suggestions than it won.

## What it did

The model scored the first 24 suggestions together, unless the context
model knew a pair with a neighboring word. It used the position, case,
length, frequency, shared letters at both ends and edit distances with and
without accents. Its 21 weights came from 984 German and 1,100 Italian
pairs in [MERLIN v1.2](https://hdl.handle.net/20.500.12124/59).

It was a small version of the [grouped ranker](form-ranking.md), without
the counts from other documents of the same domain. Dictionaries do not
have such documents, and most of the gain did not carry over.

## What we measured

We compared the complete, untimed suggestions of the bundles with and
without the model. External pairs come from the sources of the
[external reserve](external-reserve.md), without words from the training
pairs. The regression lists are those of the
[speed comparisons](suggestions.md). Merged words are inputs such as
"zuspät" whose correction is two words. We took them from the same
corpora. Earlier samples left them out because they only accept single
words as targets.

| Locale | Sample | Pairs | First without | First with | Won | Lost |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| de_DE | External | 6,018 | 3,930 | 3,933 | 6 | 3 |
| de_DE | Regression lists | 3,812 | 3,382 | 3,377 | 0 | 5 |
| de_DE | Merged words | 537 | 175 | 159 | 0 | 16 |
| de_DE | MERLIN (training) | 1,579 | 1,134 | 1,133 | 0 | 1 |
| it_IT | External | 741 | 551 | 552 | 1 | 0 |
| it_IT | Merged words | 208 | 92 | 90 | 0 | 2 |
| it_IT | MERLIN (training) | 978 | 764 | 764 | 0 | 0 |

Two kinds of typos explain most of the losses:

- **Merged words.** No training pair has a target of two words, so the model
  learned to avoid suggestions with a space. The frequency table does not
  contain phrases either. The model replaced "zu spät" with "spät" and
  "zu wenig" with "wenig".
- **Swapped letters.** All five losses in the regression lists are such typos.
  In four of them, the first two letters are swapped. The model then preferred
  words with the same first letter, for example "im" instead of "mild" for
  "imld". Only 4% of the training pairs are swaps. The regression lists contain
  many of them (31%), so they exaggerate this problem. In the external German
  pairs, the share is 2%.

## Why we did not repair it

We replayed the choice for all 13,873 pairs. Larger margins between the
scores only made the damage smaller. If the model must not replace a phrase
or a swap, three wins and three losses remain outside the training pairs.
Training with merged words fixed more of them, but lost more single words than
it won with every margin.

Training on all samples together won 155 and lost 106 of the other 11,316
pairs in five-fold cross-validation, a net gain of 0.4%. The model then knows
the kind of typos in each sample, so new text would gain less. If we try this
again, the main error model is the better place, because it already knows
typical edits and the context. The samples should then contain merged words.
