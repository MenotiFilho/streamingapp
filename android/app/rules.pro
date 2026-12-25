# The bridge: Rust exports HostBridge's functions by name, and finds the
# callbacks' methods by name.
-keep class dev.streamingapp.tv.HostBridge { *; }
-keep interface dev.streamingapp.tv.HostCallbacks { *; }
-keep class * implements dev.streamingapp.tv.HostCallbacks { *; }

# Media3's FFmpeg library registers its native methods by name, finds these
# classes by name and calls growOutputBuffer by name.
-keep class androidx.media3.decoder.ffmpeg.** { *; }
-keep class androidx.media3.decoder.SimpleDecoderOutputBuffer { *; }
