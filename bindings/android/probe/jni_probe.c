#include "frame_probe.h"
#include <jni.h>
#include <stdlib.h>

static void throw_named(JNIEnv *env, const char *klass, const char *msg) {
    if ((*env)->ExceptionCheck(env)) return;
    jclass c = (*env)->FindClass(env, klass);
    if (c) {
        (*env)->ThrowNew(env, c, msg);
        (*env)->DeleteLocalRef(env, c);
    }
}

/* One bounded native call, one owned headless context, one byte-array result.
   No JNI callbacks, process-global state, retained pointers, device access or TTY. */
JNIEXPORT jbyteArray JNICALL Java_org_libgibson_probe_GibsonProbe_nativeFrame(
        JNIEnv *env, jclass unused, jint cols, jint rows, jint key) {
    (void)unused;
    uint8_t *packet = NULL;
    size_t len = 0;
    int rc = gbp_frame(cols, rows, key, &packet, &len);
    if (rc != 0 || len > GBP_MAX_OUTPUT) {
        free(packet);
        throw_named(env, rc == -1 ? "java/lang/IllegalArgumentException" :
                    "java/lang/IllegalStateException", "Gibson headless probe refused");
        return NULL;
    }
    jbyteArray result = (*env)->NewByteArray(env, (jsize)len);
    if (result) (*env)->SetByteArrayRegion(env, result, 0, (jsize)len, (const jbyte *)packet);
    free(packet);
    if ((*env)->ExceptionCheck(env)) return NULL;
    return result;
}
