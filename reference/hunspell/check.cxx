// Copyright 2026 Sebastian Software GmbH and contributors
// SPDX-License-Identifier: Apache-2.0
//
// Asks Hunspell about the words on standard input, one per line in UTF-8. Prints a
// line for each word: 1 or 0 for accepted or rejected, the first suggestion,
// or all suggestions separated by tabs.
//
// Usage: check spell|suggest|all <affix file> <dictionary file> < words
//
// With "measure", it prints how long Hunspell needs instead. This is the counterpart
// of MeasureSpeed.java and measure_speed.rs. It reads the words that Lucene has been
// asked about, runs in one thread, and counts only the second round.
//
// Usage: check measure <directory with dictionaries and expected> <name>

#include <iconv.h>

#include <chrono>
#include <fstream>
#include <iostream>
#include <string>
#include <vector>

#include "hunspell.hxx"

namespace {

// Returns an empty string if the text cannot be converted.
std::string convert(iconv_t converter, std::string text) {
  std::string converted(text.size() * 4 + 4, '\0');
  char* input = text.data();
  char* output = converted.data();
  size_t input_left = text.size();
  size_t output_left = converted.size();
  iconv(converter, nullptr, nullptr, nullptr, nullptr);
  if (iconv(converter, &input, &input_left, &output, &output_left) ==
      static_cast<size_t>(-1)) {
    return {};
  }
  converted.resize(converted.size() - output_left);
  return converted;
}

using Clock = std::chrono::steady_clock;

double microseconds_since(Clock::time_point start) {
  return std::chrono::duration<double, std::micro>(Clock::now() - start).count();
}

int measure(const std::string& directory, const std::string& name) {
  const std::string files = directory + "/dictionaries/" + name;
  auto start = Clock::now();
  Hunspell hunspell((files + ".aff").c_str(), (files + ".dic").c_str());
  std::cout << name << " load: " << microseconds_since(start) / 1000 << " ms\n";

  const iconv_t encoder = iconv_open(hunspell.get_dict_encoding().c_str(), "UTF-8");
  for (const std::string kind : {"check", "suggest"}) {
    std::vector<std::string> words;
    std::ifstream lines(directory + "/expected/" + name + "/" + kind + ".tsv");
    for (std::string line; std::getline(lines, line);) {
      const size_t end = line.find('\t');
      const std::string word = convert(encoder, line.substr(0, end));
      if (!word.empty() && line.compare(end + 1, 7, "timeout") != 0) {
        words.push_back(word);
      }
    }
    for (int round = 0; round < 2; round++) {
      start = Clock::now();
      for (const std::string& word : words) {
        kind == "check" ? hunspell.spell(word) : !hunspell.suggest(word).empty();
      }
    }
    std::cout << name << ' ' << kind << ": " << microseconds_since(start) / words.size()
              << " us per word\n";
  }
  return 0;
}

}  // namespace

int main(int argc, char** argv) {
  if (argc == 4 && argv[1] == std::string("measure")) {
    return measure(argv[2], argv[3]);
  }
  if (argc != 4) {
    std::cerr << "usage: check spell|suggest|all <affix file> <dictionary file> < words\n";
    return 2;
  }
  const bool all = argv[1] == std::string("all");
  const bool is_suggesting = all || argv[1] == std::string("suggest");
  Hunspell hunspell(argv[2], argv[3]);
  const std::string encoding = hunspell.get_dict_encoding();
  const iconv_t encoder = iconv_open(encoding.c_str(), "UTF-8");
  const iconv_t decoder = iconv_open("UTF-8", encoding.c_str());
  const iconv_t failed = reinterpret_cast<iconv_t>(-1);
  if (encoder == failed || decoder == failed) {
    std::cerr << "unknown encoding " << encoding << '\n';
    return 1;
  }
  for (std::string word; std::getline(std::cin, word);) {
    const std::string encoded = convert(encoder, word);
    if (!is_suggesting) {
      std::cout << (!encoded.empty() && hunspell.spell(encoded));
    } else if (!encoded.empty()) {
      const auto suggestions = hunspell.suggest(encoded);
      for (size_t i = 0; i < suggestions.size(); ++i) {
        if (i != 0) std::cout << '\t';
        std::cout << convert(decoder, suggestions[i]);
        if (!all) break;
      }
    }
    std::cout << '\n';
  }
}
