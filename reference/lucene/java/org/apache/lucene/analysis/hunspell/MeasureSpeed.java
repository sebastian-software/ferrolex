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

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Locale;
import java.util.function.Consumer;

/**
 * Prints how long Lucene needs for the words that {@link WriteExpectations} has written.
 *
 * <p>Everything runs in one thread. The first round warms up the JVM, the second one counts.
 *
 * <pre>java ... MeasureSpeed &lt;directory with dictionaries and expected&gt; &lt;name&gt;...</pre>
 */
public final class MeasureSpeed {
  private MeasureSpeed() {}

  public static void main(String[] args) throws Exception {
    Path directory = Path.of(args[0]);
    for (String name : List.of(args).subList(1, args.length)) {
      Path files = directory.resolve("dictionaries");
      long start = System.nanoTime();
      Dictionary dictionary = load(files.resolve(name + ".aff"), files.resolve(name + ".dic"));
      double loading = (System.nanoTime() - start) / 1e6;
      System.out.printf(Locale.ROOT, "%s load: %.1f ms%n", name, loading);

      var hunspell = new Hunspell(dictionary, TimeoutPolicy.NO_TIMEOUT, () -> {});
      var suggester = new Suggester(dictionary).withSuggestibleEntryCache();
      Path expected = directory.resolve("expected").resolve(name);
      measure(name, expected, "check", hunspell::spell);
      measure(name, expected, "suggest", word -> suggester.suggestNoTimeout(word, () -> {}));
    }
  }

  /** Tolerates mistakes only where a dictionary cannot be loaded otherwise. */
  private static Dictionary load(Path aff, Path dic) throws Exception {
    try {
      return WriteExpectations.load(aff, dic, false);
    } catch (Exception | AssertionError e) {
      return WriteExpectations.load(aff, dic, true);
    }
  }

  private static void measure(String name, Path expected, String kind, Consumer<String> action)
      throws Exception {
    List<String> words =
        Files.readAllLines(expected.resolve(kind + ".tsv")).stream()
            .map(line -> line.split("\t", -1))
            .filter(line -> !line[1].equals("timeout"))
            .map(line -> line[0])
            .toList();
    double duration = 0;
    for (int round = 0; round < 2; round++) {
      long start = System.nanoTime();
      words.forEach(action);
      duration = (System.nanoTime() - start) / 1e3;
    }
    System.out.printf(
        Locale.ROOT, "%s %s: %.2f us per word%n", name, kind, duration / words.size());
  }
}
