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

import java.nio.ByteBuffer;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HexFormat;
import java.util.List;
import java.util.Random;

/**
 * Writes down how Java and Lucene treat random UTF-8 input and random affix conditions.
 *
 * <p>Usage: {@code WritePrimitives <output>}
 */
public final class WritePrimitives {
  private static final int[] BYTES = {
    'a', 'b', 0x7f, 0x80, 0x9f, 0xa0, 0xbf, 0xc0, 0xc2, 0xc3, 0xdf, 0xe0, 0xe2, 0xed, 0xef, 0xf0,
    0xf1, 0xf4, 0xf5, 0xff
  };

  private static final String[] CONDITION_PARTS = {
    "a", "a", "b", "b", "c", "é", "і", "x", ".", "[ab]", "[^a]", "[", "]", "^", "-", "$", "(", ")",
    "(a|b)", "(^|[^a])", "(?<!a)", "|", "*", "+", "?", "\\", "\"", "{", "}", "{1}", "{1,2}", "1",
    "&", "~", "#", "@", "<", ">", "[^a^b]", "[a-c]", "[-a]", "[a-]", "\\.", "\\d", "'", "/", ",",
    " "
  };

  private static final String WORD_CHARS = "aaabbbcxéі^$(|)-\"#1.'";

  private WritePrimitives() {}

  public static void main(String[] args) throws Exception {
    Path output = Path.of(args[0]);
    Files.createDirectories(output);
    var random = new Random(20261225);

    List<String> decoded = new ArrayList<>();
    for (int i = 0; i < 20_000; i++) {
      byte[] bytes = new byte[1 + random.nextInt(8)];
      for (int j = 0; j < bytes.length; j++) {
        bytes[j] = (byte) BYTES[random.nextInt(BYTES.length)];
      }
      String text =
          StandardCharsets.UTF_8
              .newDecoder()
              .onMalformedInput(CodingErrorAction.REPLACE)
              .decode(ByteBuffer.wrap(bytes))
              .toString();
      var hex = HexFormat.of();
      decoded.add(hex.formatHex(bytes) + "\t" + hex.formatHex(text.getBytes("UTF-8")));
    }
    Files.write(output.resolve("utf8.tsv"), decoded);

    List<String> conditions = new ArrayList<>();
    for (int i = 0; i < 60_000; i++) {
      var condition = new StringBuilder();
      int parts = 1 + random.nextInt(5);
      for (int j = 0; j < parts; j++) {
        condition.append(CONDITION_PARTS[random.nextInt(CONDITION_PARTS.length)]);
      }
      String strip = randomWord(random, 3);
      AffixKind kind = random.nextBoolean() ? AffixKind.PREFIX : AffixKind.SUFFIX;
      if (random.nextInt(3) == 0) {
        // Conditions usually contain the strip text.
        if (kind == AffixKind.PREFIX) condition.insert(0, strip);
        else condition.append(strip);
      }
      var line = new StringBuilder(kind == AffixKind.PREFIX ? "P" : "S");
      line.append('\t').append(strip).append('\t').append(condition);
      try {
        var compiled = AffixCondition.compile(kind, strip, condition.toString(), "");
        line.append("\tok");
        for (int j = 0; j < 12; j++) {
          String word = randomWord(random, 5);
          line.append('\t').append(word).append('\t').append(compiled.acceptsStem(word) ? 1 : 0);
        }
      } catch (RuntimeException e) {
        line.append("\terror");
      }
      conditions.add(line.toString());
    }
    Files.write(output.resolve("conditions.tsv"), conditions);
  }

  private static String randomWord(Random random, int maxLength) {
    var word = new StringBuilder();
    for (int i = random.nextInt(maxLength + 1); i > 0; i--) {
      word.append(WORD_CHARS.charAt(random.nextInt(WORD_CHARS.length())));
    }
    return word.toString();
  }
}
