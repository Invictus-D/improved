#!/usr/bin/env bash
set -euo pipefail

PROJECT_DIR="$(cd "$(dirname "$0")" && pwd)"
SDK_ROOT="${ANDROID_HOME:-$HOME/Android/Sdk}"
NDK_ROOT="${ANDROID_NDK_ROOT:-$SDK_ROOT/ndk/29.0.14206865}"
BUILD_TOOLS="$SDK_ROOT/build-tools/35.0.0"
PLATFORM_JAR="$SDK_ROOT/platforms/android-35/android.jar"

BUILD_MODE="${1:-release}"
case "$BUILD_MODE" in
    release|--debug) ;;
    *) echo "Usage: $0 [release|--debug]" >&2; exit 2 ;;
esac
if [ "$#" -gt 1 ]; then echo "Unexpected extra arguments" >&2; exit 2; fi
OUT_DIR="$PROJECT_DIR/build/apk"
STAGE_DIR="$OUT_DIR/stage"
LIB_DIR="$STAGE_DIR/lib/arm64-v8a"
JAVA_CLASSES_DIR="$OUT_DIR/classes"
DEX_DIR="$OUT_DIR/dex"
RES_ZIP="$OUT_DIR/resources.zip"
UNSIGNED_APK="$OUT_DIR/app-unsigned.apk"
ALIGNED_APK="$OUT_DIR/app-aligned.apk"
if [ "$BUILD_MODE" = "--debug" ]; then
    FINAL_APK="$OUT_DIR/improved-debug.apk"
else
    FINAL_APK="$OUT_DIR/improved-1.1.2-beta.apk"
fi
SIGNING_PROPS="$PROJECT_DIR/android/release-signing.properties"

if [ "$BUILD_MODE" != "--debug" ]; then
    if [ ! -f "$SIGNING_PROPS" ]; then
        echo "ERROR: Missing $SIGNING_PROPS — create your release keystore first."
        exit 1
    fi
    # Parse KEY=VALUE lines safely without executing shell syntax from properties.
    while IFS= read -r line || [ -n "$line" ]; do
        case "$line" in
            ''|'#'*) continue ;;
            STORE_FILE=*) STORE_FILE="${line#STORE_FILE=}" ;;
            KEY_ALIAS=*) KEY_ALIAS="${line#KEY_ALIAS=}" ;;
            STORE_PASSWORD=*) STORE_PASSWORD="${line#STORE_PASSWORD=}" ;;
            KEY_PASSWORD=*) KEY_PASSWORD="${line#KEY_PASSWORD=}" ;;
        esac
    done < "$SIGNING_PROPS"

    if [ -z "${STORE_FILE:-}" ] || [ ! -f "$STORE_FILE" ]; then
        echo "ERROR: Release keystore not found at ${STORE_FILE:-<unset>}"
        exit 1
    fi
    if [ -z "${KEY_ALIAS:-}" ] || [ -z "${STORE_PASSWORD:-}" ] || [ -z "${KEY_PASSWORD:-}" ]; then
        echo "ERROR: Missing KEY_ALIAS, STORE_PASSWORD, or KEY_PASSWORD in $SIGNING_PROPS"
        exit 1
    fi
fi

export ANDROID_HOME="$SDK_ROOT"
export ANDROID_SDK_ROOT="$SDK_ROOT"
export ANDROID_NDK_ROOT="$NDK_ROOT"
export ANDROID_NDK="$NDK_ROOT"
export ANDROID_JAR="$PLATFORM_JAR"
export ANDROID_PLATFORM="35"

echo "[1/6] Building Rust release shared library for arm64-v8a..."
cd "$PROJECT_DIR"
cargo ndk -t arm64-v8a -o "$OUT_DIR/jniLibs" build --release --locked

echo "[2/6] Compiling Java notification & activity classes..."
rm -rf "$JAVA_CLASSES_DIR" "$DEX_DIR"
mkdir -p "$JAVA_CLASSES_DIR" "$DEX_DIR"
javac --release 11 \
    -classpath "$PLATFORM_JAR" \
    -d "$JAVA_CLASSES_DIR" \
    "$PROJECT_DIR"/android/src/com/app/improved/*.java

"$BUILD_TOOLS/d8" \
    --release \
    --min-api 24 \
    --lib "$PLATFORM_JAR" \
    --output "$DEX_DIR" \
    "$JAVA_CLASSES_DIR"/com/app/improved/*.class

echo "[3/6] Preparing APK resources..."
rm -rf "$STAGE_DIR"
mkdir -p "$LIB_DIR"
cp "$OUT_DIR/jniLibs/arm64-v8a/libslint_habit_tracker.so" "$LIB_DIR/"
cp "$DEX_DIR/classes.dex" "$STAGE_DIR/"

"$BUILD_TOOLS/aapt2" compile \
    --dir "$PROJECT_DIR/android/res" \
    -o "$RES_ZIP"

if [ "$BUILD_MODE" = "--debug" ]; then
    "$BUILD_TOOLS/aapt2" link \
        -o "$UNSIGNED_APK" \
        -I "$PLATFORM_JAR" \
        --manifest "$PROJECT_DIR/android/AndroidManifest.xml" \
        --debug-mode \
        --min-sdk-version 24 \
        --target-sdk-version 35 \
        "$RES_ZIP"
else
    "$BUILD_TOOLS/aapt2" link \
        -o "$UNSIGNED_APK" \
        -I "$PLATFORM_JAR" \
        --manifest "$PROJECT_DIR/android/AndroidManifest.xml" \
        --min-sdk-version 24 \
        --target-sdk-version 35 \
        "$RES_ZIP"
fi

echo "[4/6] Packaging native library & classes.dex into APK..."
(cd "$STAGE_DIR" && zip -q -r -0 "$UNSIGNED_APK" lib classes.dex)

echo "[5/6] Aligning APK..."
"$BUILD_TOOLS/zipalign" -P 16 -f 4 "$UNSIGNED_APK" "$ALIGNED_APK"

if [ "$BUILD_MODE" = "--debug" ]; then
    DEBUG_KS="$PROJECT_DIR/android/debug.keystore"
    if [ ! -f "$DEBUG_KS" ]; then
        keytool -genkeypair -v \
            -keystore "$DEBUG_KS" \
            -storepass android \
            -alias androiddebugkey \
            -keypass android \
            -keyalg RSA \
            -keysize 2048 \
            -validity 10000 \
            -dname "CN=Android Debug,O=Android,C=US"
    fi
    echo "[6/6] Signing debug APK with debug keystore..."
    "$BUILD_TOOLS/apksigner" sign \
        --ks "$DEBUG_KS" \
        --ks-pass pass:android \
        --key-pass pass:android \
        --out "$FINAL_APK" \
        "$ALIGNED_APK"
else
    echo "[6/6] Signing release APK with permanent release keystore..."
    export STORE_PASSWORD KEY_PASSWORD
    "$BUILD_TOOLS/apksigner" sign \
        --ks "$STORE_FILE" \
        --ks-key-alias "$KEY_ALIAS" \
        --ks-pass env:STORE_PASSWORD \
        --key-pass env:KEY_PASSWORD \
        --v1-signing-enabled true \
        --v2-signing-enabled true \
        --v3-signing-enabled true \
        --out "$FINAL_APK" \
        "$ALIGNED_APK"
fi

"$BUILD_TOOLS/apksigner" verify --print-certs "$FINAL_APK"
echo ""
echo "APK built successfully: $FINAL_APK"
ls -lh "$FINAL_APK"
