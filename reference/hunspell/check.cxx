// Copyright 2026 Sebastian Software GmbH and contributors
// SPDX-License-Identifier: Apache-2.0
//
// Asks Hunspell about the words on standard input, one per line in UTF-8. Prints a
// line for each word: 1 or 0 for accepted or rejected, or the first suggestion.
//
// Usage: check spell|suggest <affix file> <dictionary file> < words

#include <iconv.h>

#include <iostream>
#include <string>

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

}  // namespace

int main(int argc, char** argv) {
  if (argc != 4) {
    std::cerr << "usage: check spell|suggest <affix file> <dictionary file> < words\n";
    return 2;
  }
  const bool is_suggesting = argv[1] == std::string("suggest");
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
      if (!suggestions.empty()) {
        std::cout << convert(decoder, suggestions.front());
      }
    }
    std::cout << '\n';
  }
}
