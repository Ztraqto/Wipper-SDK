/* The Wipper SDK: other programs record with Wipper, receive its sound and operate it.
 *
 * Link wipper_sdk.dll (Windows, import library wipper_sdk.dll.lib) or libwipper_sdk.dylib
 * (macOS). The program ships the Engine of the SDK's release package (wipper-engine) beside the
 * library or beside itself; Wipper itself need not be installed.
 *
 * - Record: a WipperRecorder makes the program a Wipper source. It records the program's own
 *   window by default, sends the program's sound with a WipperAudioSender (or records what the
 *   PC plays, or no sound), and sets the quality and the folder. The Engine starts as a background child
 *   process when needed and quits by itself a few seconds after the last recorder is freed.
 * - Timelapse: a recorder also records a timelapse of the work in the program over many sessions
 *   (wipper_recorder_start_timelapse); all timelapses can be listed, checked and exported.
 * - Receive: the sound of every live Wipper instance (wipper_instances, WipperReceiver).
 * - Host: a DAW registers itself (WipperHost); the Wipper plugin it hosts then records the
 *   window it names and takes its commands (WIPPER_ACTION_*).
 *
 * Calls return WIPPER_OK (0) or a negative WIPPER_ERROR_*; wipper_last_error() says why.
 * Strings are UTF-8 and NUL-terminated. Call nothing from the audio thread except
 * wipper_audio_sender_write. Recorders may be used from several threads; senders, receivers
 * and hosts from one thread at a time.
 *
 * SPDX-License-Identifier: MIT
 */
#ifndef WIPPER_SDK_H
#define WIPPER_SDK_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The version of this header. Check wipper_sdk_version() >= the version that added a function
   before calling it. */
#define WIPPER_SDK_VERSION 3

#define WIPPER_OK 0
#define WIPPER_ERROR_INVALID_ARGUMENT (-1)
/* Another operation of the recorder still waits for the Engine, or a recording runs. */
#define WIPPER_ERROR_BUSY (-2)
/* No recording to stop, pause or resume; no such Wipper instance or timelapse. */
#define WIPPER_ERROR_NOT_FOUND (-3)
/* The Engine was not found or could not be started. */
#define WIPPER_ERROR_ENGINE (-4)
/* The recording settings cannot be recorded (codec, container, size). */
#define WIPPER_ERROR_SETTINGS (-5)
#define WIPPER_ERROR_IO (-6)
#define WIPPER_ERROR_INTERNAL (-7)

uint32_t wipper_sdk_version(void);
/* The calling thread's last error, valid until its next failing call. */
const char* wipper_last_error(void);

/* ---- Engine ----------------------------------------------------------------------------- */

/* 1 when an Engine runs in the user's session. */
int32_t wipper_engine_running(void);
/* Starts the Engine as a background child process (no window), unless one runs. `path`: NULL =
   the newest of the shipped one (beside this library or the program) and the installed Wipper's.
   `pid` (may be NULL) receives its process id, 0 when one ran already.
   A recorder does this by itself; call it to have the Engine ready earlier. */
int32_t wipper_engine_start(const char* path, uint32_t* pid);

/* ---- Recording -------------------------------------------------------------------------- */

typedef struct WipperRecorder WipperRecorder;

/* `name`: the program's name, the start of the files' names. NULL on failure. */
WipperRecorder* wipper_recorder_new(const char* name);
/* Stops its recording and its timelapse, if they run, and frees it. */
void wipper_recorder_free(WipperRecorder* recorder);
/* Its key: its sound's channel and its entry among the Wipper instances. */
uint64_t wipper_recorder_key(WipperRecorder* recorder);

#define WIPPER_TARGET_OWN_WINDOW 0 /* the program's main window (the default) */
#define WIPPER_TARGET_WINDOW 1     /* `window`: Windows HWND, macOS CGWindowID */
#define WIPPER_TARGET_MONITOR 2    /* `monitor`: 0 = the main one */
#define WIPPER_TARGET_REGION 3     /* `region`: left, top, right, bottom in physical pixels */
#define WIPPER_TARGET_NONE 4       /* sound only */
int32_t wipper_recorder_set_target(WipperRecorder* recorder, int32_t kind, int64_t window, uint32_t monitor, const int32_t* region);

#define WIPPER_AUDIO_PROGRAM 0 /* the program sends it (a WipperAudioSender; the default) */
#define WIPPER_AUDIO_SYSTEM 1  /* what the PC plays */
/* No sound (SDK version 3): the file has the picture alone, without a sound track. Not with
   WIPPER_TARGET_NONE or "wav". It needs an Engine of 1.1.3 or newer: when an older one runs, the
   recording does not start and the status says why. */
#define WIPPER_AUDIO_NONE 2
int32_t wipper_recorder_set_audio_source(WipperRecorder* recorder, int32_t source);

#define WIPPER_CONSTANT_RATE_ON 1  /* the same number of frames every second */
#define WIPPER_CONSTANT_RATE_OFF 2 /* frames only when the picture changes */

/* 0, NULL and -1 (cursor, whose 0 is off) keep the user's Wipper setting. A program compiled with
   an earlier header, where the structure is smaller, goes on working. */
typedef struct WipperQuality {
    uint32_t struct_size; /* sizeof(WipperQuality) */
    uint32_t max_width;
    uint32_t max_height;
    uint32_t fps;
    uint32_t quality; /* 1..100 */
    uint32_t max_kbps;
    const char* video_codec; /* "h264", "hevc", "av1" */
    const char* container;   /* "mp4", "mov", "mkv", "webm", "gif" */
    const char* audio_codec; /* "aac", "opus", "flac", "pcm", "pcm_f32", "wav" */
    uint32_t audio_kbps;
    uint32_t audio_sample_rate; /* 44100 or 48000 */
    int32_t cursor;             /* the mouse pointer: 1 on, 0 off, -1 the user's setting */
    /* SDK version 3: */
    uint32_t keyframe_seconds; /* from one key frame to the next, at most */
    int32_t constant_rate;     /* WIPPER_CONSTANT_RATE_* */
} WipperQuality;
int32_t wipper_recorder_set_quality(WipperRecorder* recorder, const WipperQuality* quality);

/* `dir`: NULL = the user's Wipper folder. `file_name`: NULL or "" = the program's name. */
int32_t wipper_recorder_set_output(WipperRecorder* recorder, const char* dir, const char* file_name);
/* The Engine to start when none runs: NULL = as wipper_engine_start finds it. */
int32_t wipper_recorder_set_engine_path(WipperRecorder* recorder, const char* path);

/* Starts a recording; `take` (may be NULL) receives its id. The status tells when it records,
   or why it failed. */
int32_t wipper_recorder_start(WipperRecorder* recorder, uint64_t* take);
int32_t wipper_recorder_stop(WipperRecorder* recorder);
int32_t wipper_recorder_pause(WipperRecorder* recorder);
int32_t wipper_recorder_resume(WipperRecorder* recorder);

#define WIPPER_STATE_IDLE 0
#define WIPPER_STATE_STARTING 1 /* a start waits for the Engine */
#define WIPPER_STATE_RECORDING 2
#define WIPPER_STATE_PAUSED 3
#define WIPPER_STATE_SAVING 4   /* stopped; the end of the file is being written */

typedef struct WipperStatus {
    uint32_t struct_size; /* set to sizeof(WipperStatus) before the call */
    int32_t state;        /* WIPPER_STATE_* */
    int32_t engine_running;
    double seconds; /* of the current recording, or the last */
    uint64_t bytes;
    uint64_t take;
    char file[4096];  /* the file being written (known up to a second after the start), or the last saved; "" when none */
    char error[1024]; /* why the last operation or recording failed; "" when it did not */
} WipperStatus;
int32_t wipper_recorder_status(WipperRecorder* recorder, WipperStatus* status);

/* The program's sound, for its audio thread: one sender per recorder, 1 to 8 channels. */
typedef struct WipperAudioSender WipperAudioSender;
WipperAudioSender* wipper_audio_sender_new(WipperRecorder* recorder, double sample_rate, uint32_t channels);
/* `channels`: one pointer per channel, each to `frames` floats. Never blocks or allocates.
   Returns 1 when sent, 0 when not (a full ring or a malformed block: the position still
   advances, and the recording gets silence there), WIPPER_ERROR_INVALID_ARGUMENT for a NULL
   pointer. wipper_last_error() does not tell of it: to keep a message allocates. */
int32_t wipper_audio_sender_write(WipperAudioSender* sender, const float* const* channels, uint32_t frames);
void wipper_audio_sender_free(WipperAudioSender* sender);

/* ---- Timelapses (SDK version 2) ---------------------------------------------------------

   The work in the program as a silent fast video or in full length with sound, over as many
   sessions as it takes, beside the recordings above. It is recorded only while the program (or
   one it started) is in front, in segments that an export makes one video. The computer records
   one timelapse at a time: the first asked for. */

#define WIPPER_TIMELAPSE_FAST 0 /* a picture every interval_ms, played at 30 a second, no sound */
#define WIPPER_TIMELAPSE_FULL 1 /* in full length, with the recorder's sound */

/* What it shows, its quality and its folder are the recorder's when it is started. 0 and NULL are
   the defaults; `id` is needed. */
typedef struct WipperTimelapse {
    uint32_t struct_size; /* sizeof(WipperTimelapse) */
    int32_t mode;         /* WIPPER_TIMELAPSE_FAST or _FULL */
    /* Which one it is: keep it with the document and give the same to go on with it. 1 to 64
       letters, digits, - and _ (a UUID). */
    const char* id;
    const char* name;     /* what is made, the start of the files' names; NULL = the recorder's */
    uint32_t interval_ms; /* 100..60000; 0 = 1000 */
    int32_t microphone;   /* 1: the user's microphone too (FULL) */
    /* The picture's size (even); 0 = what is recorded has. It stays as it was at the first
       segment, like the largest size, the frame rate and the codec. */
    uint32_t canvas_width;
    uint32_t canvas_height;
} WipperTimelapse;

/* Records a timelapse until it is stopped or the recorder is freed. Called again: changes it. */
int32_t wipper_recorder_start_timelapse(WipperRecorder* recorder, const WipperTimelapse* timelapse);
int32_t wipper_recorder_stop_timelapse(WipperRecorder* recorder);

#define WIPPER_TIMELAPSE_OFF 0
#define WIPPER_TIMELAPSE_STARTING 1
#define WIPPER_TIMELAPSE_RECORDING 2
#define WIPPER_TIMELAPSE_HIDDEN 3   /* waits: what it records is minimized or cannot be seen */
#define WIPPER_TIMELAPSE_STILL 4    /* waits: nothing changes (FAST) */
#define WIPPER_TIMELAPSE_AWAY 5     /* waits: another program is in front */
#define WIPPER_TIMELAPSE_NO_SPACE 6 /* waits: the drives are full */
#define WIPPER_TIMELAPSE_OTHER 7    /* waits: another program's or project's is recorded */
#define WIPPER_TIMELAPSE_PROBLEM 8  /* `error` says why; it is tried again */

typedef struct WipperTimelapseStatus {
    uint32_t struct_size; /* set to sizeof(WipperTimelapseStatus) before the call */
    int32_t state;        /* WIPPER_TIMELAPSE_OFF ... */
    double seconds;       /* of the segment being recorded: how long it plays */
    uint64_t bytes;
    char id[128];
    char file[4096]; /* the segment being recorded; "" when none */
    char error[1024];
} WipperTimelapseStatus;
int32_t wipper_recorder_timelapse_status(WipperRecorder* recorder, WipperTimelapseStatus* status);

/* A timelapse as its production records say: its closed segments, not the one being recorded. */
typedef struct WipperTimelapseInfo {
    char id[128];
    char name[256];
    uint32_t segments;
    uint32_t missing; /* segments whose files are gone */
    int32_t has_fast;
    int32_t has_full;
    uint64_t length_ms;   /* how long it plays */
    uint64_t recorded_ms; /* how long the work it shows took */
    uint64_t idle_ms;     /* the playing time nobody worked in */
    uint64_t bytes;
    uint64_t last_ms; /* when the last of it was recorded or exported (ms since 1970, UTC) */
} WipperTimelapseInfo;
/* Every timelapse in the user's Wipper folders (other programs' and DAW projects' too) and in
   `dir` (one given to wipper_recorder_set_output; may be NULL), the last recorded first. Writes up
   to `max` to `out` (may be NULL); returns how many there are, or an error. */
int32_t wipper_timelapses(const char* dir, WipperTimelapseInfo* out, uint32_t max);

#define WIPPER_TROUBLE_MISSING 1 /* the file is gone */
#define WIPPER_TROUBLE_CHANGED 2 /* the file is not the one recorded */
#define WIPPER_TROUBLE_RECORD 3  /* the record was changed at this file's entry */
typedef struct WipperTrouble {
    int32_t kind; /* WIPPER_TROUBLE_* */
    char file[256];
} WipperTrouble;
/* Compares a timelapse's files with its record. Returns how many troubles there are (0: they
   agree), or an error. Reads the videos whole: it can take minutes. */
int32_t wipper_timelapse_check(const char* id, const char* dir, WipperTrouble* out, uint32_t max);

#define WIPPER_EXPORT_STANDARD 0
#define WIPPER_EXPORT_HIGH 1
#define WIPPER_EXPORT_SMALL 2

#define WIPPER_CARDS_NONE 0
#define WIPPER_CARDS_DAYS 1  /* where it goes on on another day. card_text: with {n}, {date}, {zone} */
#define WIPPER_CARDS_STOPS 2 /* at every stop. card_text: the word for "stopped", card_text2: "went on" */

/* 0 and NULL are the defaults; `id` is needed. */
typedef struct WipperExportOptions {
    uint32_t struct_size; /* sizeof(WipperExportOptions) */
    /* 0: as recorded, nothing is encoded again. 2..1000: no sound, and what was recorded in full
       length this many times as fast. */
    uint32_t speed;
    const char* id;
    const char* dir;    /* as for wipper_timelapses */
    const char* file;   /* the MP4 to write (a number is added when it is there); NULL = one named
                           after the timelapse in the Timelapse folder */
    const char* engine; /* the Engine to start when none runs; NULL = as wipper_engine_start finds it */
    int32_t quality;    /* WIPPER_EXPORT_STANDARD ..., of what `speed` encodes */
    int32_t silent;     /* 1: without sound */
    int32_t skip_idle;  /* 1: without the time nobody worked in the program */
    int32_t cards;      /* WIPPER_CARDS_*: three seconds of black with a text */
    const char* card_text; /* NULL = English */
    const char* card_text2;
} WipperExportOptions;

/* Makes one video of a timelapse in the background; what is being recorded until now is in it.
   NULL on failure. */
typedef struct WipperExport WipperExport;
WipperExport* wipper_timelapse_export(const WipperExportOptions* options);

#define WIPPER_EXPORT_RUNNING 0 /* or waiting: one export at a time */
#define WIPPER_EXPORT_DONE 1
#define WIPPER_EXPORT_FAILED 2
#define WIPPER_EXPORT_CANCELLED 3
typedef struct WipperExportStatus {
    uint32_t struct_size; /* set to sizeof(WipperExportStatus) before the call */
    int32_t state;        /* WIPPER_EXPORT_RUNNING ... */
    float progress;       /* 0 to 1 */
    char file[4096];      /* the video, when it is done */
    char error[1024];
} WipperExportStatus;
/* Ask at least every few seconds while it runs. */
int32_t wipper_export_status(WipperExport* export_, WipperExportStatus* status);
int32_t wipper_export_cancel(WipperExport* export_);
/* Frees the handle; an export that still runs goes on. */
void wipper_export_free(WipperExport* export_);

/* ---- Receiving ------------------------------------------------------------------------- */

typedef struct WipperInstance {
    uint64_t key;
    uint32_t pid; /* its process: the DAW or the program */
    double sample_rate;
    char name[256]; /* the DAW track's name or the program's; "" when unknown */
} WipperInstance;

/* Writes up to `max` live instances to `out` (may be NULL) and returns how many there are. */
int32_t wipper_instances(WipperInstance* out, uint32_t max);

typedef struct WipperReceiver WipperReceiver;

typedef struct WipperBlock {
    uint32_t channels;
    uint32_t frames;
    double sample_rate;
    uint64_t position; /* the first sample, counted from the instance's first: a jump is a gap */
    uint64_t time_ns;  /* when it was written */
} WipperBlock;

WipperReceiver* wipper_receiver_open(uint64_t key);
/* The most floats one block can need. */
uint32_t wipper_receiver_max_samples(WipperReceiver* receiver);
/* Reads the next block into `samples` (planar: channel 0's frames, then channel 1's...).
   Returns 1 with a block, 0 when none waits, or an error. A block larger than `capacity`
   floats is dropped with WIPPER_ERROR_INVALID_ARGUMENT; `block` still gives its size. */
int32_t wipper_receiver_read(WipperReceiver* receiver, float* samples, uint32_t capacity, WipperBlock* block);
/* Waits up to `timeout_ms` for a block; 1 when one waits. */
int32_t wipper_receiver_wait(WipperReceiver* receiver, uint32_t timeout_ms);
void wipper_receiver_free(WipperReceiver* receiver);

/* ---- Hosts (DAWs) ---------------------------------------------------------------------- */

typedef struct WipperHost WipperHost;

/* Registers this process. `window`: its main window (Windows HWND, macOS CGWindowID); 0 = let
   Wipper find it. NULL on failure. */
WipperHost* wipper_host_register(const char* name, const char* version, int64_t window);
int32_t wipper_host_set_window(WipperHost* host, int64_t window);
/* The Wipper instances in this program, as wipper_instances. */
int32_t wipper_host_instances(WipperHost* host, WipperInstance* out, uint32_t max);

#define WIPPER_ACTION_TOGGLE 1 /* start (with the user's countdown), or stop the running take */
#define WIPPER_ACTION_START 2
#define WIPPER_ACTION_STOP 3
#define WIPPER_ACTION_PAUSE 4
#define WIPPER_ACTION_RESUME 5
/* The timelapse of the instance's project (SDK version 2). The plugin has to be Wipper 1.1.2
   or newer: an older one ignores them. */
#define WIPPER_ACTION_TIMELAPSE_TOGGLE 6
#define WIPPER_ACTION_TIMELAPSE_ON 7
#define WIPPER_ACTION_TIMELAPSE_OFF 8
/* Asks the instance `key` to act as its own button would, within about 100 ms.
   WIPPER_ERROR_BUSY while the previous command is still on its way. */
int32_t wipper_host_send(WipperHost* host, uint64_t key, int32_t action);
/* What the timelapse of the project open in this program does (SDK version 2). */
int32_t wipper_host_timelapse_status(WipperHost* host, WipperTimelapseStatus* status);
/* Unregisters and frees. */
void wipper_host_free(WipperHost* host);

#ifdef __cplusplus
}
#endif

#endif
