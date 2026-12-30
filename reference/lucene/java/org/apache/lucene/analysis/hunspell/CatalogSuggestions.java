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

package org.apache.lucene.analysis.hunspell;

import java.nio.file.Files;
import java.nio.file.Path;

/** Write one ordered Lucene suggestion list per test row, marking deadlines explicitly. */
public final class CatalogSuggestions {
  private CatalogSuggestions() {}

  public static void main(String[] args) throws Exception {
    Path dictionaries = Path.of(args[0]);
    try (var files = Files.newDirectoryStream(Path.of(args[1]), "*.cases")) {
      for (Path cases : files) {
        String locale = cases.getFileName().toString().replace(".cases", "");
        Path aff = dictionaries.resolve(locale + ".aff");
        Path dic = dictionaries.resolve(locale + ".dic");
        Dictionary dictionary = WriteExpectations.load(aff, dic, locale.equals("bn_BD"));
        var suggester = new Suggester(dictionary).withSuggestibleEntryCache();
        var results = Files.readAllLines(cases).parallelStream()
            .map(line -> suggestions(suggester, line.split("\t", 2)[0])).toList();
        Files.write(cases.resolveSibling(locale + ".lucene"), results);
        System.err.println(locale);
      }
    }
  }

  private static String suggestions(Suggester suggester, String word) {
    long deadline = System.nanoTime() + 1_000_000_000L;
    try {
      return String.join("\t", suggester.suggestNoTimeout(word, () -> {
        if (System.nanoTime() - deadline > 0) throw new java.util.concurrent.CancellationException();
      }));
    } catch (java.util.concurrent.CancellationException e) {
      return "#timeout";
    }
  }
}
