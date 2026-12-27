/* Records the main monitor and the computer's sound for ten seconds.
 *
 * Beside the built program: the SDK's library and wipper-engine, both from the package's lib folder.
 *
 * SPDX-License-Identifier: MIT
 */
#include "wipper_sdk.h"

#include <stdio.h>

#ifdef _WIN32
#include <windows.h>
static void wait_ms(unsigned ms) { Sleep(ms); }
#else
#include <unistd.h>
static void wait_ms(unsigned ms) { usleep(ms * 1000); }
#endif

static WipperStatus status_of(WipperRecorder* recorder) {
    WipperStatus status = {sizeof status};
    wipper_recorder_status(recorder, &status);
    return status;
}

/* Waits while the recorder is in `state`, up to 30 seconds. */
static WipperStatus while_in(WipperRecorder* recorder, int32_t state) {
    WipperStatus status = status_of(recorder);
    for (int i = 0; i < 300 && status.state == state; i++) {
        wait_ms(100);
        status = status_of(recorder);
    }
    return status;
}

static int record(WipperRecorder* recorder) {
    if (wipper_recorder_set_target(recorder, WIPPER_TARGET_MONITOR, 0, 0, NULL) != WIPPER_OK ||
        wipper_recorder_set_audio_source(recorder, WIPPER_AUDIO_SYSTEM) != WIPPER_OK ||
        wipper_recorder_start(recorder, NULL) != WIPPER_OK) {
        printf("cannot start: %s\n", wipper_last_error());
        return 1;
    }
    WipperStatus status = while_in(recorder, WIPPER_STATE_STARTING);
    if (status.state != WIPPER_STATE_RECORDING) {
        printf("cannot record: %s\n", status.error);
        return 1;
    }
    printf("recording\n");
    wait_ms(10000);
    if (wipper_recorder_stop(recorder) != WIPPER_OK) {
        printf("cannot stop: %s\n", wipper_last_error());
        return 1;
    }
    while_in(recorder, WIPPER_STATE_RECORDING);
    status = while_in(recorder, WIPPER_STATE_SAVING);
    if (status.error[0] != 0) {
        printf("not saved: %s\n", status.error);
        return 1;
    }
    printf("saved %s\n", status.file);
    return 0;
}

int main(void) {
    WipperRecorder* recorder = wipper_recorder_new("Wipper SDK example");
    if (recorder == NULL) {
        printf("%s\n", wipper_last_error());
        return 1;
    }
    int result = record(recorder);
    wipper_recorder_free(recorder);
    return result;
}
