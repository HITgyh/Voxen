// Minimal native OPUS-MT CPU INT8 bridge: Rust (C ABI) -> C++ -> CTranslate2.
// No Python interpreter, subprocess, network service, or CUDA is used here.

#include "voxen_translation_bridge.h"

#include <cstdlib>
#include <cstring>
#include <exception>
#include <filesystem>
#include <fstream>
#include <memory>
#include <new>
#include <stdexcept>
#include <string>
#include <unordered_set>
#include <vector>

#include <ctranslate2/translator.h>
#include <sentencepiece_processor.h>

#include <nlohmann/json.hpp>

namespace {

constexpr const char* kBridgeVersion =
    "voxen-translation-bridge/1.0 (CTranslate2 4.9.3, SentencePiece 0.1.99, CPU INT8)";

char* duplicate_string(const std::string& value) {
  char* result = static_cast<char*>(std::malloc(value.size() + 1));
  if (!result) {
    return nullptr;
  }
  std::memcpy(result, value.data(), value.size());
  result[value.size()] = '\0';
  return result;
}

int32_t set_error(char** out_error, int32_t code, const std::string& message) {
  if (out_error) {
    *out_error = duplicate_string(message);
  }
  return code;
}

bool is_valid_utf8(const std::string& text) {
  const auto* bytes = reinterpret_cast<const unsigned char*>(text.data());
  const size_t size = text.size();
  size_t i = 0;
  while (i < size) {
    const unsigned char c = bytes[i];
    size_t needed = 0;
    if (c <= 0x7F) {
      needed = 1;
    } else if ((c & 0xE0) == 0xC0) {
      needed = 2;
      if (c < 0xC2) return false;
    } else if ((c & 0xF0) == 0xE0) {
      needed = 3;
    } else if ((c & 0xF8) == 0xF0) {
      needed = 4;
      if (c > 0xF4) return false;
    } else {
      return false;
    }
    if (i + needed > size) return false;
    for (size_t k = 1; k < needed; ++k) {
      if ((bytes[i + k] & 0xC0) != 0x80) return false;
    }
    if (needed == 3) {
      const unsigned char c1 = bytes[i + 1];
      if (c == 0xE0 && c1 < 0xA0) return false;
      if (c == 0xED && c1 >= 0xA0) return false;
    } else if (needed == 4) {
      const unsigned char c1 = bytes[i + 1];
      if (c == 0xF0 && c1 < 0x90) return false;
      if (c == 0xF4 && c1 >= 0x90) return false;
    }
    i += needed;
  }
  return true;
}

bool is_trimmed_empty(const std::string& text) {
  for (unsigned char c : text) {
    if (c != ' ' && c != '\t' && c != '\r' && c != '\n') return false;
  }
  return true;
}

std::string trim_ascii_whitespace(const std::string& value) {
  size_t begin = 0;
  size_t end = value.size();
  auto is_space = [](unsigned char c) {
    return c == ' ' || c == '\t' || c == '\r' || c == '\n';
  };
  while (begin < end && is_space(static_cast<unsigned char>(value[begin]))) ++begin;
  while (end > begin && is_space(static_cast<unsigned char>(value[end - 1]))) --end;
  return value.substr(begin, end - begin);
}

bool is_special_output_token(const std::string& token) {
  if (token.empty()) return true;
  if (token == "</s>" || token == "<s>" || token == "<pad>" || token == "<unk>") return true;
  if (token.size() >= 4 && token.rfind(">>", 0) == 0 && token.compare(token.size() - 2, 2, "<<") == 0) {
    return true;
  }
  return false;
}

}  // namespace

struct VoxenTranslationModel {
  std::string model_dir;
  std::string target_language_token;
  int32_t beam_size = 1;
  size_t max_decoding_length = 256;
  std::unordered_set<std::string> vocabulary;
  std::unique_ptr<sentencepiece::SentencePieceProcessor> source_spm;
  std::unique_ptr<sentencepiece::SentencePieceProcessor> target_spm;
  std::unique_ptr<ctranslate2::Translator> translator;

  std::vector<std::string> tokenize_source(const std::string& text) const {
    std::vector<std::string> pieces;
    auto status = source_spm->Encode(text, &pieces);
    if (!status.ok()) {
      throw std::runtime_error(std::string("SentencePiece source encode failed: ") + status.error_message());
    }
    std::vector<std::string> tokens;
    tokens.reserve(pieces.size() + 2);
    if (!target_language_token.empty()) {
      tokens.push_back(target_language_token);
    }
    for (const auto& piece : pieces) {
      if (vocabulary.find(piece) != vocabulary.end()) {
        tokens.push_back(piece);
      } else {
        tokens.push_back("<unk>");
      }
    }
    tokens.emplace_back("</s>");
    return tokens;
  }

  std::string decode_target(const std::vector<std::string>& tokens) const {
    std::vector<std::string> pieces;
    pieces.reserve(tokens.size());
    for (const auto& token : tokens) {
      if (!is_special_output_token(token)) pieces.push_back(token);
    }
    std::string result;
    auto status = target_spm->Decode(pieces, &result);
    if (!status.ok()) {
      throw std::runtime_error(std::string("SentencePiece target decode failed: ") + status.error_message());
    }
    return trim_ascii_whitespace(result);
  }

  std::string translate(const std::string& input) {
    const auto source_tokens = tokenize_source(input);
    ctranslate2::TranslationOptions options;
    options.beam_size = static_cast<size_t>(beam_size);
    options.num_hypotheses = 1;
    options.max_decoding_length = max_decoding_length;

    std::vector<std::vector<std::string>> batch;
    batch.push_back(source_tokens);
    auto results = translator->translate_batch(batch, options);
    if (results.empty() || results[0].hypotheses.empty()) {
      throw std::runtime_error("CTranslate2 returned no translation hypothesis");
    }
    return decode_target(results[0].hypotheses[0]);
  }
};

extern "C" {

const char* voxen_translation_bridge_version(void) {
  return kBridgeVersion;
}

int32_t voxen_translation_model_create(const char* model_dir,
                                       const char* target_language_token,
                                       int32_t intra_threads,
                                       int32_t beam_size,
                                       VoxenTranslationModel** out_model,
                                       char** out_error) {
  if (out_error) *out_error = nullptr;
  if (out_model) *out_model = nullptr;
  if (!out_model) {
    return set_error(out_error, VOXEN_TRANSLATION_INVALID_ARGUMENT, "out_model must not be NULL");
  }
  if (!model_dir || model_dir[0] == '\0') {
    return set_error(out_error, VOXEN_TRANSLATION_INVALID_ARGUMENT, "model_dir must not be NULL or empty");
  }
  if (intra_threads <= 0 || intra_threads > 256) {
    return set_error(out_error, VOXEN_TRANSLATION_INVALID_ARGUMENT, "intra_threads must be between 1 and 256");
  }
  if (beam_size <= 0 || beam_size > 64) {
    return set_error(out_error, VOXEN_TRANSLATION_INVALID_ARGUMENT, "beam_size must be between 1 and 64");
  }

  namespace fs = std::filesystem;
  try {
    const fs::path model_path(model_dir);
    if (!fs::exists(model_path) || !fs::is_directory(model_path)) {
      return set_error(out_error, VOXEN_TRANSLATION_MODEL_NOT_FOUND,
                       std::string("model directory not found: ") + model_dir);
    }
    const char* required_files[] = {
        "model.bin", "config.json", "source.spm", "target.spm", "shared_vocabulary.json", "vocab.json",
    };
    for (const char* file : required_files) {
      if (!fs::is_regular_file(model_path / file)) {
        return set_error(out_error, VOXEN_TRANSLATION_MODEL_NOT_FOUND,
                         std::string("required model file missing: ") + (model_path / file).string());
      }
    }

    auto model = std::make_unique<VoxenTranslationModel>();
    model->model_dir = model_path.string();
    model->target_language_token = target_language_token ? target_language_token : "";
    model->beam_size = beam_size;

    // Tokenizer assets: shared_vocabulary.json is the CTranslate2 vocabulary list.
    {
      std::ifstream vocab_file(model_path / "shared_vocabulary.json", std::ios::binary);
      if (!vocab_file) {
        return set_error(out_error, VOXEN_TRANSLATION_TOKENIZER_LOAD_FAILED,
                         "could not open shared_vocabulary.json");
      }
      nlohmann::json vocab_json = nlohmann::json::parse(vocab_file);
      if (!vocab_json.is_array()) {
        return set_error(out_error, VOXEN_TRANSLATION_TOKENIZER_LOAD_FAILED,
                         "shared_vocabulary.json is not a JSON array");
      }
      for (const auto& entry : vocab_json) {
        if (entry.is_string()) {
          model->vocabulary.insert(entry.get<std::string>());
        }
      }
      if (model->vocabulary.empty()) {
        return set_error(out_error, VOXEN_TRANSLATION_TOKENIZER_LOAD_FAILED,
                         "shared_vocabulary.json contains no tokens");
      }
      if (!model->target_language_token.empty() &&
          model->vocabulary.find(model->target_language_token) == model->vocabulary.end()) {
        return set_error(out_error, VOXEN_TRANSLATION_INVALID_ARGUMENT,
                         "target_language_token is not present in the model vocabulary: " +
                             model->target_language_token);
      }
    }
    try {
      model->source_spm = std::make_unique<sentencepiece::SentencePieceProcessor>();
      auto source_status = model->source_spm->Load((model_path / "source.spm").string());
      if (!source_status.ok()) {
        return set_error(out_error, VOXEN_TRANSLATION_TOKENIZER_LOAD_FAILED,
                         std::string("failed to load source.spm: ") + source_status.error_message());
      }
      model->target_spm = std::make_unique<sentencepiece::SentencePieceProcessor>();
      auto target_status = model->target_spm->Load((model_path / "target.spm").string());
      if (!target_status.ok()) {
        return set_error(out_error, VOXEN_TRANSLATION_TOKENIZER_LOAD_FAILED,
                         std::string("failed to load target.spm: ") + target_status.error_message());
      }
    } catch (const std::exception& error) {
      return set_error(out_error, VOXEN_TRANSLATION_TOKENIZER_LOAD_FAILED,
                       std::string("tokenizer initialization failed: ") + error.what());
    }

    try {
      ctranslate2::ReplicaPoolConfig pool_config;
      pool_config.num_threads_per_replica = static_cast<size_t>(intra_threads);
      model->translator = std::make_unique<ctranslate2::Translator>(
          model_path.string(),
          ctranslate2::Device::CPU,
          ctranslate2::ComputeType::INT8,
          std::vector<int>{0},
          false,
          pool_config);
    } catch (const std::exception& error) {
      return set_error(out_error, VOXEN_TRANSLATION_MODEL_LOAD_FAILED,
                       std::string("CTranslate2 model load failed: ") + error.what());
    } catch (...) {
      return set_error(out_error, VOXEN_TRANSLATION_MODEL_LOAD_FAILED,
                       "CTranslate2 model load failed with unknown error");
    }

    *out_model = model.release();
    return VOXEN_TRANSLATION_OK;
  } catch (const std::bad_alloc&) {
    return set_error(out_error, VOXEN_TRANSLATION_OUT_OF_MEMORY, "out of memory while creating model");
  } catch (const std::exception& error) {
    return set_error(out_error, VOXEN_TRANSLATION_MODEL_LOAD_FAILED,
                     std::string("model creation failed: ") + error.what());
  } catch (...) {
    return set_error(out_error, VOXEN_TRANSLATION_MODEL_LOAD_FAILED,
                     "model creation failed with unknown error");
  }
}

int32_t voxen_translation_translate(VoxenTranslationModel* model,
                                    const char* input_utf8,
                                    char** out_text,
                                    size_t* out_length,
                                    char** out_error) {
  if (out_error) *out_error = nullptr;
  if (out_length) *out_length = 0;
  if (out_text) *out_text = nullptr;
  if (!model) {
    return set_error(out_error, VOXEN_TRANSLATION_INVALID_ARGUMENT, "model handle is NULL");
  }
  if (!out_text || !out_length) {
    return set_error(out_error, VOXEN_TRANSLATION_INVALID_ARGUMENT, "out_text and out_length must not be NULL");
  }
  if (!input_utf8) {
    return set_error(out_error, VOXEN_TRANSLATION_INVALID_ARGUMENT, "input is NULL");
  }
  try {
    const std::string input(input_utf8);
    if (is_trimmed_empty(input)) {
      return set_error(out_error, VOXEN_TRANSLATION_INVALID_ARGUMENT, "input must not be empty");
    }
    if (!is_valid_utf8(input)) {
      return set_error(out_error, VOXEN_TRANSLATION_INVALID_ARGUMENT, "input is not valid UTF-8");
    }
    std::string output = model->translate(input);
    if (output.empty()) {
      return set_error(out_error, VOXEN_TRANSLATION_TRANSLATION_FAILED,
                       "translation produced empty output");
    }
    char* buffer = duplicate_string(output);
    if (!buffer) {
      return set_error(out_error, VOXEN_TRANSLATION_OUT_OF_MEMORY, "out of memory while copying output");
    }
    *out_text = buffer;
    *out_length = output.size();
    return VOXEN_TRANSLATION_OK;
  } catch (const std::bad_alloc&) {
    return set_error(out_error, VOXEN_TRANSLATION_OUT_OF_MEMORY, "out of memory during translation");
  } catch (const std::exception& error) {
    return set_error(out_error, VOXEN_TRANSLATION_TRANSLATION_FAILED,
                     std::string("translation failed: ") + error.what());
  } catch (...) {
    return set_error(out_error, VOXEN_TRANSLATION_TRANSLATION_FAILED,
                     "translation failed with unknown error");
  }
}

void voxen_translation_model_destroy(VoxenTranslationModel* model) {
  delete model;
}

void voxen_translation_free(char* pointer) {
  std::free(pointer);
}

}  // extern "C"
