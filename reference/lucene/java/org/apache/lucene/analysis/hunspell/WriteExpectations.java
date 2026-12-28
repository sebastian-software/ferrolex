/*
 * Copyright 2026 Sebastian Software GmbH and contributors
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

// Part of ferrolex, not of Apache Lucene. The package gives access to Lucene's
// package-private classes.
package org.apache.lucene.analysis.hunspell;

import java.io.BufferedWriter;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Random;
import java.util.Set;
import java.util.TreeSet;
import java.util.concurrent.Callable;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;

/**
 * Runs Lucene on Hunspell dictionaries and writes down what it does, so that ferrolex can be
 * compared with it.
 *
 * <p>Usage: {@code WriteExpectations <dictionaries> <output> [<sampled roots> <suggestions>]}
 *
 * <p>The first directory contains pairs of {@code .aff} and {@code .dic} files, optionally with
 * {@code .good} and {@code .wrong} word lists. For every pair, a directory with tab-separated files
 * is written. The words are generated from the dictionary with a fixed seed.
 */
public final class WriteExpectations {
  /** Separates the elements of a list within a column. */
  private static final String SEPARATOR = "\u001f";

  private static final long WORD_LIMIT_NANOS = 5_000_000_000L;

  private final Path aff;
  private final Path dic;
  private final Path output;
  private final int sampledRoots;
  private final int suggestionCount;
  private final Random random = new Random(20261225);
  private final Deadline deadline = new Deadline();
  private boolean hasSupplementary;

  private WriteExpectations(
      Path aff, Path dic, Path output, int sampledRoots, int suggestionCount) {
    this.aff = aff;
    this.dic = dic;
    this.output = output;
    this.sampledRoots = sampledRoots;
    this.suggestionCount = suggestionCount;
  }

  public static void main(String[] args) throws Exception {
    Path dictionaries = Path.of(args[0]);
    Path output = Path.of(args[1]);
    int sampledRoots = args.length > 2 ? Integer.parseInt(args[2]) : 1500;
    int suggestionCount = args.length > 3 ? Integer.parseInt(args[3]) : 300;

    Set<Path> pairs = new TreeSet<>();
    try (var files = Files.newDirectoryStream(dictionaries, "*.aff")) {
      for (Path file : files) pairs.add(file);
    }
    int threads = Math.max(1, Runtime.getRuntime().availableProcessors() / 2);
    var executor = Executors.newFixedThreadPool(threads);
    List<Future<String>> results = new ArrayList<>();
    for (Path aff : pairs) {
      String name = aff.getFileName().toString().replaceAll("\\.aff$", "");
      Path dic = aff.resolveSibling(name + ".dic");
      if (!Files.exists(dic)) continue;
      var task =
          new WriteExpectations(aff, dic, output.resolve(name), sampledRoots, suggestionCount);
      results.add(executor.submit(() -> name + ": " + task.run()));
    }
    boolean isComplete = true;
    for (var result : results) {
      try {
        System.out.println(result.get());
      } catch (ExecutionException e) {
        e.getCause().printStackTrace();
        isComplete = false;
      }
    }
    executor.shutdownNow();
    System.exit(isComplete ? 0 : 1);
  }

  private String run() throws Exception {
    Files.createDirectories(output);
    Dictionary dictionary = null;
    List<String> status = new ArrayList<>();
    for (boolean isTolerant : new boolean[] {false, true}) {
      String name = isTolerant ? "tolerant" : "default";
      try {
        Dictionary loaded = load(aff, dic, isTolerant);
        if (dictionary == null) {
          dictionary = loaded;
          status.add("used\t" + name);
        }
        status.add(name + "\tloaded");
      } catch (Exception | AssertionError e) {
        status.add(name + "\terror\t" + String.valueOf(e.getMessage()).replaceAll("\\s+", " "));
      }
    }
    Path statusFile = output.resolve("status.tsv");
    // It is written last, so that it only exists if the results are complete.
    Files.deleteIfExists(statusFile);
    if (dictionary == null) {
      Files.write(statusFile, status);
      return "cannot be loaded";
    }

    writeEntries(dictionary);
    List<String> roots = sampleRoots(dictionary);
    var words = new LinkedHashSet<String>();
    words.addAll(readWords("good"));
    words.addAll(readWords("wrong"));
    var typos = new LinkedHashSet<String>(readWords("wrong"));
    writeForms(dictionary, roots, words, typos);
    generateWords(roots, words, typos);
    writeChecks(dictionary, words);
    int slow = writeSuggestions(dictionary, typos);
    writeFragments(dictionary);
    Files.write(statusFile, status);
    return words.size() + " words, " + slow + " slow suggestions";
  }

  /** Loads a dictionary, on request with all three tolerance switches of {@link Dictionary}. */
  static Dictionary load(Path aff, Path dic, boolean isTolerant) throws Exception {
    try (var affix = Files.newInputStream(aff);
        var words = Files.newInputStream(dic)) {
      return new Dictionary(affix, List.of(words), false, SortingStrategy.inMemory()) {
        @Override
        protected boolean tolerateAffixRuleCountMismatches() {
          return isTolerant;
        }

        @Override
        protected boolean tolerateRepRuleCountMismatches() {
          return isTolerant;
        }

        @Override
        protected boolean tolerateDuplicateConversionMappings() {
          return isTolerant;
        }
      };
    }
  }

  private List<String> readWords(String extension) throws IOException {
    String name = aff.getFileName().toString().replaceAll("aff$", extension);
    Path file = aff.resolveSibling(name);
    if (!Files.exists(file)) return List.of();
    return new String(Files.readAllBytes(file), StandardCharsets.UTF_8)
        .lines()
        .map(String::trim)
        .filter(WriteExpectations::isPrintable)
        .toList();
  }

  private BufferedWriter writer(String name) throws IOException {
    return Files.newBufferedWriter(output.resolve(name), StandardCharsets.UTF_8);
  }

  /** Characters outside the BMP and control characters are not compared. */
  private static boolean isPrintable(String word) {
    return !word.isEmpty()
        && word.chars().noneMatch(c -> c < ' ' || Character.isSurrogate((char) c));
  }

  /** The dictionary entries in the order of the hash table. */
  private void writeEntries(Dictionary dictionary) throws IOException {
    List<String> lines = new ArrayList<>();
    dictionary.words.processAllWords(
        1,
        Integer.MAX_VALUE,
        false,
        entry -> {
          String root = entry.root().toString();
          hasSupplementary |= root.chars().anyMatch(c -> Character.isSurrogate((char) c));
          if (!isPrintable(root)) return;
          var line = new StringBuilder(root);
          var forms = entry.forms();
          for (int i = 0; i < forms.length; i++) {
            line.append('\t');
            char[] flags = dictionary.flagLookup.getFlags(forms.ints[forms.offset + i]);
            for (int j = 0; j < flags.length; j++) {
              if (j > 0) line.append(',');
              line.append((int) flags[j]);
            }
          }
          if (dictionary.formStep() > 1) {
            var entries = dictionary.lookupEntries(root);
            for (int i = 0; i < entries.size(); i++) {
              line.append('\t').append(entries.get(i).getMorphologicalData());
            }
          }
          lines.add(line.toString());
        });
    Files.write(output.resolve("entries.tsv"), lines);
  }

  private List<String> sampleRoots(Dictionary dictionary) {
    List<String> roots = new ArrayList<>();
    int[] count = {0};
    dictionary.words.processAllWords(
        1,
        Integer.MAX_VALUE,
        false,
        entry -> {
          String root = entry.root().toString();
          if (!isPrintable(root)) return;
          count[0]++;
          if (roots.size() < sampledRoots) {
            roots.add(root);
          } else {
            int index = random.nextInt(count[0]);
            if (index < sampledRoots) roots.set(index, root);
          }
        });
    return roots;
  }

  /** Word forms of single entries, and entries for a few word forms. */
  private void writeForms(
      Dictionary dictionary, List<String> roots, Set<String> words, Set<String> typos)
      throws IOException {
    var generator = new WordFormGenerator(dictionary);
    try (var forms = writer("forms.tsv");
        var compressed = writer("compress.tsv")) {
      int compressions = 0;
      int attempts = 0;
      for (int i = 0; i < roots.size(); i++) {
        String root = roots.get(i);
        List<String> all;
        try {
          all =
              generator.getAllWordForms(root, new CallLimit(3000)).stream()
                  .map(AffixedWord::getWord)
                  .toList();
        } catch (CallLimit.Exceeded | StackOverflowError | IndexOutOfBoundsException e) {
          continue;
        }
        if (all.stream().anyMatch(w -> !isPrintable(w))) continue;
        if (i < 400) {
          forms.write(root + "\t" + String.join(SEPARATOR, all) + "\n");
        }
        for (int j = 0; j < Math.min(3, all.size()); j++) {
          String form = all.get(random.nextInt(all.size()));
          words.add(form);
          if (j == 0) typos.add(misspell(form, root));
        }
        if (all.size() >= 2 && compressions < 40 && attempts++ < 80) {
          var requested = new LinkedHashSet<String>();
          for (int j = 0; j < 4; j++) requested.add(all.get(random.nextInt(all.size())));
          var forbidden = new TreeSet<String>();
          if (compressions % 2 == 0) forbidden.add(all.get(random.nextInt(all.size())));
          forbidden.removeAll(requested);
          try {
            var result =
                generator.compress(List.copyOf(requested), forbidden, new CallLimit(20_000));
            compressed.write(String.join(SEPARATOR, requested) + "\t");
            compressed.write(String.join(SEPARATOR, forbidden) + "\t");
            compressed.write(result == null ? "none\n" : "found\t" + describe(result) + "\n");
            compressions++;
          } catch (CallLimit.Exceeded | StackOverflowError | IndexOutOfBoundsException e) {
            // The next root may be simpler.
          }
        }
      }
    }
  }

  private static String describe(EntrySuggestion suggestion) {
    return describe(suggestion.getEntriesToEdit())
        + "\t"
        + describe(suggestion.getEntriesToAdd())
        + "\t"
        + String.join(SEPARATOR, suggestion.getExtraGeneratedWords());
  }

  private static String describe(List<DictEntry> entries) {
    return String.join(
        SEPARATOR, entries.stream().map(e -> e.getStem() + "/" + displayFlags(e.getFlags())).toList());
  }

  // Lucene treats each UTF-16 code unit as a separate simple flag. Compression can
  // return just half of an emoji flag. Match ferrolex's print_flag for each unit.
  private static String displayFlags(String flags) {
    var text = new StringBuilder(flags.length());
    for (int i = 0; i < flags.length(); i++) {
      char flag = flags.charAt(i);
      text.append(Character.isSurrogate(flag) ? '\uFFFD' : flag);
    }
    return text.toString();
  }

  private void generateWords(List<String> roots, Set<String> words, Set<String> typos) {
    for (int i = 0; i < roots.size(); i++) {
      String root = roots.get(i);
      String other = roots.get(random.nextInt(roots.size()));
      words.add(root);
      words.add(titleCase(root));
      words.add(root.toUpperCase(Locale.ROOT));
      words.add(root.toLowerCase(Locale.ROOT));
      words.add(root + other.toLowerCase(Locale.ROOT));
      words.add(root + "-" + other);
      words.add(misspell(root, other));
      if (i % 20 == 0) {
        words.add(root + ".");
        words.add(root + "...");
        words.add("-" + root);
        words.add(root + "-");
        words.add(root + other + roots.get(random.nextInt(roots.size())));
        words.add(random.nextInt(1000) + root);
        words.add(random.nextInt(1000) + "." + random.nextInt(1000));
        words.add(random.nextInt(1000) + "," + random.nextInt(1000) + "-" + random.nextInt(9));
      }
      String typo = misspell(root, other);
      typos.add(
          switch (i % 10) {
            case 0 -> titleCase(typo);
            case 1 -> typo.toUpperCase(Locale.ROOT);
            case 2 -> typo + "-" + other;
            case 3 -> root + other;
            case 4 -> misspell(typo, other);
            default -> typo;
          });
    }
  }

  private static String titleCase(String word) {
    return Character.toUpperCase(word.charAt(0)) + word.substring(1);
  }

  /** Changes one or two adjacent characters. */
  private String misspell(String word, String charSource) {
    int position = random.nextInt(word.length());
    String before = word.substring(0, position);
    String after = word.substring(position + 1);
    char c = charSource.charAt(random.nextInt(charSource.length()));
    String result =
        switch (random.nextInt(4)) {
          case 0 -> before + after;
          case 1 -> before + c + word.substring(position);
          case 2 -> before + c + after;
          default ->
              after.isEmpty()
                  ? word + c
                  : before + after.charAt(0) + word.charAt(position) + after.substring(1);
        };
    return result.isEmpty() ? word : result;
  }

  private void writeChecks(Dictionary dictionary, Set<String> words) throws Exception {
    var hunspell = new Hunspell(dictionary, TimeoutPolicy.NO_TIMEOUT, deadline);
    try (var checks = writer("check.tsv");
        var stems = writer("stems.tsv")) {
      int index = 0;
      for (String word : words) {
        if (!isPrintable(word)) continue;
        String result = within(() -> hunspell.spell(word) ? "1" : "0");
        checks.write(word + "\t" + (result == null ? "timeout" : result) + "\n");
        if (index++ % 3 == 0) {
          String roots = within(() -> String.join(SEPARATOR, hunspell.getRoots(word)));
          stems.write(word + "\t" + (roots == null ? "timeout" : "found\t" + roots) + "\n");
        }
      }
    }
  }

  private int writeSuggestions(Dictionary dictionary, Set<String> typos) throws Exception {
    var hunspell = new Hunspell(dictionary, TimeoutPolicy.NO_TIMEOUT, deadline);
    List<String> wrong = readWords("wrong");
    List<String> shuffled = new ArrayList<>(typos);
    // Words from a list come first, the others in random order.
    int fixed = new LinkedHashSet<>(wrong).size();
    Collections.shuffle(shuffled.subList(fixed, shuffled.size()), random);
    List<String> selected = new ArrayList<>();
    for (String typo : shuffled) {
      if (selected.size() >= suggestionCount) break;
      if (!isPrintable(typo)) continue;
      String isCorrect = within(() -> hunspell.spell(typo) ? "1" : "0");
      if (!"1".equals(isCorrect) || wrong.contains(typo)) selected.add(typo);
    }

    // With the cache, Lucene visits the entries in another order. This can decide which of
    // many homonyms are used. ferrolex always has the cache.
    var suggester = new Suggester(dictionary).withSuggestibleEntryCache();
    List<String> lines =
        selected.parallelStream().map(typo -> typo + "\t" + suggest(suggester, typo)).toList();
    Files.write(output.resolve("suggest.tsv"), lines);
    return (int) lines.stream().filter(line -> line.endsWith("\ttimeout")).count();
  }

  private static String suggest(Suggester suggester, String typo) {
    var limit = new Deadline();
    limit.restart();
    try {
      return "found\t" + String.join(SEPARATOR, suggester.suggestNoTimeout(typo, limit));
    } catch (StringIndexOutOfBoundsException e) {
      // Lucene fails if the misspelled word becomes empty.
      return "found\t";
    } catch (Deadline.Exceeded | StackOverflowError | IndexOutOfBoundsException e) {
      return "timeout";
    }
  }

  private void writeFragments(Dictionary dictionary) throws Exception {
    List<String> lines = new ArrayList<>();
    // Characters outside the BMP have other n-grams in Java.
    for (int n = 2; n <= 4 && !hasSupplementary; n++) {
      int size = n;
      String result;
      try {
        result =
            within(
                () ->
                    "" + NGramFragmentChecker.fromAllSimpleWords(size, dictionary, deadline)
                        .hashCount());
      } catch (IllegalArgumentException e) {
        result = "error";
      }
      lines.add(n + "\t" + (result == null ? "timeout" : result));
    }
    Files.write(output.resolve("fragments.tsv"), lines);
  }

  /** Runs a calculation, or returns null if it takes too long, never ends, or fails. */
  private String within(Callable<String> calculation) throws Exception {
    deadline.restart();
    try {
      return calculation.call();
    } catch (Deadline.Exceeded | StackOverflowError | IndexOutOfBoundsException e) {
      return null;
    }
  }

  private static final class Deadline implements Runnable {
    private static final class Exceeded extends RuntimeException {}

    private long end;

    void restart() {
      end = System.nanoTime() + WORD_LIMIT_NANOS;
    }

    @Override
    public void run() {
      if (System.nanoTime() - end > 0) throw new Exceeded();
    }
  }

  private static final class CallLimit implements Runnable {
    private static final class Exceeded extends RuntimeException {}

    private int remaining;

    CallLimit(int calls) {
      remaining = calls;
    }

    @Override
    public void run() {
      if (--remaining < 0) throw new Exceeded();
    }
  }
}
