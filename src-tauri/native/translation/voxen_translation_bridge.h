#ifndef VOXEN_TRANSLATION_BRIDGE_H
#define VOXEN_TRANSLATION_BRIDGE_H

/*
 * Minimal C ABI bridge for native CPU INT8 OPUS-MT inference via CTranslate2.
 *
 * Lifecycle (owned by Rust):
 *   voxen_translation_model_create -> use -> voxen_translation_translate* -> voxen_translation_model_destroy
 * Every returned string (out_text or out_error) is allocated by the bridge with
 * malloc-compatible storage and MUST be released with voxen_translation_free().
 * No C++ STL type crosses this boundary.
 */

#include <stddef.h>
#include <stdint.h>

#if defined(_WIN32)
#define VOXEN_TRANSLATION_API __declspec(dllexport)
#else
#define VOXEN_TRANSLATION_API
#endif

#ifdef __cplusplus
extern "C" {
#endif

typedef struct VoxenTranslationModel VoxenTranslationModel;

typedef enum VoxenTranslationStatus {
  VOXEN_TRANSLATION_OK = 0,
  VOXEN_TRANSLATION_INVALID_ARGUMENT = 1,
  VOXEN_TRANSLATION_MODEL_NOT_FOUND = 2,
  VOXEN_TRANSLATION_MODEL_LOAD_FAILED = 3,
  VOXEN_TRANSLATION_TOKENIZER_LOAD_FAILED = 4,
  VOXEN_TRANSLATION_TRANSLATION_FAILED = 5,
  VOXEN_TRANSLATION_OUT_OF_MEMORY = 6
} VoxenTranslationStatus;

/*
 * Create a translation model from a pinned CTranslate2 INT8 model directory
 * containing model.bin, config.json, source.spm, target.spm,
 * shared_vocabulary.json, vocab.json and tokenizer_config.json.
 *
 * target_language_token: NULL or empty for models without a source-side target
 * language token (e.g. opus-mt-ja-en); ">>cmn_Hans<<" for opus-mt-en-zh.
 *
 * On success returns VOXEN_TRANSLATION_OK and stores a new model handle in
 * *out_model. On failure *out_model is NULL and (if out_error is non-NULL)
 * *out_error receives a newly allocated UTF-8 message owned by the caller.
 */
VOXEN_TRANSLATION_API int32_t voxen_translation_model_create(const char* model_dir,
                                                             const char* target_language_token,
                                                             int32_t intra_threads,
                                                             int32_t beam_size,
                                                             VoxenTranslationModel** out_model,
                                                             char** out_error);

/*
 * Translate one UTF-8 input string on CPU.
 * On success returns VOXEN_TRANSLATION_OK, writes a newly allocated
 * NUL-terminated UTF-8 buffer to *out_text and its byte length (excluding NUL)
 * to *out_length. Release *out_text with voxen_translation_free().
 * All inputs are copied before native calls; borrowed input pointers need only
 * remain valid for the duration of this function.
 */
VOXEN_TRANSLATION_API int32_t voxen_translation_translate(VoxenTranslationModel* model,
                                                          const char* input_utf8,
                                                          char** out_text,
                                                          size_t* out_length,
                                                          char** out_error);

/* Destroy a model handle and release its CTranslate2/SentencePiece resources. */
VOXEN_TRANSLATION_API void voxen_translation_model_destroy(VoxenTranslationModel* model);

/* Release a string returned in out_text or out_error. NULL is accepted. */
VOXEN_TRANSLATION_API void voxen_translation_free(char* pointer);

/* Static bridge/runtime version string; do not free. */
VOXEN_TRANSLATION_API const char* voxen_translation_bridge_version(void);

#ifdef __cplusplus
}
#endif

#endif /* VOXEN_TRANSLATION_BRIDGE_H */
