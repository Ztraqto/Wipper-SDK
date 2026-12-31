/* The C API from C, against the built library (tests/c_api.rs): the structs' layouts, the
 * errors, and the sound from a sender to a receiver. No Engine is needed. Prints what failed
 * and exits with 1, or exits with 0.
 *
 * SPDX-License-Identifier: MIT
 */
#include "wipper_sdk.h"

#include <stdio.h>
#include <string.h>

static int failures = 0;

/* WipperQuality as a program compiled with an earlier header (SDK version 2) has it. */
typedef struct Quality2 {
    uint32_t struct_size, max_width, max_height, fps, quality, max_kbps;
    const char *video_codec, *container, *audio_codec;
    uint32_t audio_kbps, audio_sample_rate;
    int32_t cursor;
} Quality2;

#define CHECK(condition)                                                              \
    do {                                                                              \
        if (!(condition)) {                                                           \
            printf("FAILED line %d: %s (%s)\n", __LINE__, #condition, wipper_last_error()); \
            failures++;                                                               \
        }                                                                             \
    } while (0)

int main(void) {
    CHECK(wipper_sdk_version() >= WIPPER_SDK_VERSION);
    CHECK(wipper_recorder_new(NULL) == NULL);
    CHECK(strlen(wipper_last_error()) > 0);

    WipperRecorder* recorder = wipper_recorder_new("C check");
    CHECK(recorder != NULL);
    int32_t empty[4] = {10, 10, 10, 20};
    CHECK(wipper_recorder_set_target(recorder, WIPPER_TARGET_REGION, 0, 0, empty) == WIPPER_ERROR_INVALID_ARGUMENT);
    CHECK(wipper_recorder_set_target(recorder, 99, 0, 0, NULL) == WIPPER_ERROR_INVALID_ARGUMENT);
    CHECK(wipper_recorder_set_target(recorder, WIPPER_TARGET_NONE, 0, 0, NULL) == WIPPER_OK);

    WipperQuality quality;
    memset(&quality, 0, sizeof quality);
    quality.cursor = -1;
    CHECK(wipper_recorder_set_quality(recorder, &quality) == WIPPER_ERROR_INVALID_ARGUMENT); /* no struct_size */
    quality.struct_size = sizeof quality;
    quality.fps = 60;
    quality.audio_codec = "wav";
    CHECK(wipper_recorder_set_quality(recorder, &quality) == WIPPER_OK);
    quality.keyframe_seconds = 2;
    quality.constant_rate = WIPPER_CONSTANT_RATE_ON;
    CHECK(wipper_recorder_set_quality(recorder, &quality) == WIPPER_OK);
    quality.constant_rate = WIPPER_CONSTANT_RATE_OFF;
    CHECK(wipper_recorder_set_quality(recorder, &quality) == WIPPER_OK);
    quality.constant_rate = 3;
    CHECK(wipper_recorder_set_quality(recorder, &quality) == WIPPER_ERROR_INVALID_ARGUMENT);
    CHECK(wipper_recorder_stop(recorder) == WIPPER_ERROR_NOT_FOUND);

    /* What follows the smaller structure is not read: these bytes would be a wrong constant_rate. */
    struct {
        Quality2 quality;
        unsigned char after[64];
    } earlier;
    memset(&earlier, 0x7f, sizeof earlier);
    earlier.quality.struct_size = sizeof earlier.quality;
    earlier.quality.max_width = earlier.quality.max_height = earlier.quality.fps = 0;
    earlier.quality.quality = earlier.quality.max_kbps = 0;
    earlier.quality.video_codec = earlier.quality.container = NULL;
    earlier.quality.audio_codec = "wav";
    earlier.quality.audio_kbps = earlier.quality.audio_sample_rate = 0;
    earlier.quality.cursor = -1;
    CHECK(sizeof(Quality2) < sizeof(WipperQuality));
    CHECK(wipper_recorder_set_quality(recorder, (const WipperQuality*)&earlier.quality) == WIPPER_OK);

    /* Neither a picture nor sound. */
    CHECK(wipper_recorder_set_audio_source(recorder, 99) == WIPPER_ERROR_INVALID_ARGUMENT);
    CHECK(wipper_recorder_set_audio_source(recorder, WIPPER_AUDIO_NONE) == WIPPER_OK);
    CHECK(wipper_recorder_start(recorder, NULL) == WIPPER_ERROR_SETTINGS);
    CHECK(wipper_recorder_set_audio_source(recorder, WIPPER_AUDIO_PROGRAM) == WIPPER_OK);

    WipperStatus status;
    memset(&status, 0x7f, sizeof status);
    status.struct_size = sizeof status;
    CHECK(wipper_recorder_status(recorder, &status) == WIPPER_OK);
    CHECK(status.state == WIPPER_STATE_IDLE);
    CHECK(status.take == 0 && status.bytes == 0 && status.file[0] == 0 && status.error[0] == 0);

    WipperAudioSender* sender = wipper_audio_sender_new(recorder, 48000.0, 2);
    CHECK(sender != NULL);
    CHECK(wipper_audio_sender_new(recorder, 48000.0, 2) == NULL); /* one per recorder */
    uint64_t key = wipper_recorder_key(recorder);

    WipperInstance instances[64];
    int32_t count = wipper_instances(instances, 64);
    int listed = 0;
    for (int32_t i = 0; i < count && i < 64; i++) {
        listed |= instances[i].key == key && instances[i].sample_rate == 48000.0 && strcmp(instances[i].name, "C check") == 0;
    }
    CHECK(listed);

    WipperReceiver* receiver = wipper_receiver_open(key);
    CHECK(receiver != NULL);
    float left[128], right[128];
    for (int i = 0; i < 128; i++) {
        left[i] = (float)i;
        right[i] = (float)-i;
    }
    const float* planes[2] = {left, right};
    CHECK(wipper_audio_sender_write(sender, planes, 128) == 1);
    CHECK(wipper_receiver_wait(receiver, 2000) == 1);

    WipperBlock block;
    float small[16];
    CHECK(wipper_receiver_read(receiver, small, 16, &block) == WIPPER_ERROR_INVALID_ARGUMENT);
    CHECK(block.channels == 2 && block.frames == 128);
    CHECK(wipper_audio_sender_write(sender, planes, 128) == 1);
    CHECK(wipper_receiver_wait(receiver, 2000) == 1);
    static float samples[1 << 16];
    CHECK(wipper_receiver_max_samples(receiver) >= 256);
    CHECK(wipper_receiver_read(receiver, samples, 1 << 16, &block) == 1);
    CHECK(block.channels == 2 && block.frames == 128 && block.sample_rate == 48000.0 && block.position == 128);
    CHECK(samples[5] == 5.0f && samples[128 + 5] == -5.0f);
    CHECK(wipper_receiver_read(receiver, samples, 1 << 16, &block) == 0);

    WipperHost* host = wipper_host_register("C check DAW", "1.0", 0);
    CHECK(host != NULL);
    CHECK(wipper_host_send(host, key ^ 1, WIPPER_ACTION_TOGGLE) == WIPPER_ERROR_NOT_FOUND);
    CHECK(wipper_host_send(host, key, 0) == WIPPER_ERROR_INVALID_ARGUMENT);
    CHECK(wipper_host_instances(host, instances, 64) >= 1);
    CHECK(wipper_host_instances(NULL, instances, 64) == WIPPER_ERROR_INVALID_ARGUMENT);
    CHECK(strstr(wipper_last_error(), "handle") != NULL);
    CHECK(wipper_receiver_open(key ^ 1) == NULL);
    CHECK(strstr(wipper_last_error(), "handle") == NULL);
    CHECK(wipper_receiver_wait(NULL, 0) == WIPPER_ERROR_INVALID_ARGUMENT);
    CHECK(strstr(wipper_last_error(), "handle") != NULL);
    CHECK(wipper_audio_sender_write(NULL, planes, 128) == WIPPER_ERROR_INVALID_ARGUMENT);

    /* Timelapses: the arguments, and what there is without one. */
    WipperTimelapse timelapse;
    memset(&timelapse, 0, sizeof timelapse);
    CHECK(wipper_recorder_start_timelapse(recorder, &timelapse) == WIPPER_ERROR_INVALID_ARGUMENT); /* no struct_size */
    timelapse.struct_size = sizeof timelapse;
    CHECK(wipper_recorder_start_timelapse(recorder, &timelapse) == WIPPER_ERROR_INVALID_ARGUMENT); /* no id */
    timelapse.id = "c-check";
    CHECK(wipper_recorder_start_timelapse(recorder, &timelapse) == WIPPER_ERROR_INVALID_ARGUMENT); /* no picture */
    CHECK(wipper_recorder_stop_timelapse(recorder) == WIPPER_ERROR_NOT_FOUND);
    static WipperTimelapseStatus lapse;
    memset(&lapse, 0x7f, sizeof lapse);
    lapse.struct_size = sizeof lapse;
    CHECK(wipper_recorder_timelapse_status(recorder, &lapse) == WIPPER_OK);
    CHECK(lapse.state == WIPPER_TIMELAPSE_OFF && lapse.seconds == 0.0 && lapse.bytes == 0);
    CHECK(lapse.id[0] == 0 && lapse.file[0] == 0 && lapse.error[0] == 0);
    lapse.state = -1;
    CHECK(wipper_host_timelapse_status(host, &lapse) == WIPPER_OK && lapse.state == WIPPER_TIMELAPSE_OFF);
    CHECK(wipper_timelapses(NULL, NULL, 0) >= 0);
    CHECK(wipper_timelapse_check("c-check-none", NULL, NULL, 0) == WIPPER_ERROR_NOT_FOUND);
    WipperExportOptions options;
    memset(&options, 0, sizeof options);
    options.struct_size = sizeof options;
    options.id = "c-check-none";
    options.cards = WIPPER_CARDS_DAYS;
    CHECK(wipper_timelapse_export(&options) == NULL);
    CHECK(strstr(wipper_last_error(), "c-check-none") != NULL);
    CHECK(wipper_export_status(NULL, NULL) == WIPPER_ERROR_INVALID_ARGUMENT);
    wipper_export_free(NULL);

    wipper_host_free(host);
    wipper_receiver_free(receiver);
    wipper_audio_sender_free(sender);
    wipper_recorder_free(recorder);
    wipper_recorder_free(NULL);
    if (failures == 0) {
        printf("ok\n");
    }
    return failures == 0 ? 0 : 1;
}
