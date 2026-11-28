# Add project specific ProGuard rules here.
# You can control the set of applied configuration files using the
# proguardFiles setting in build.gradle.
#
# For more details, see
#   http://developer.android.com/guide/developing/tools/proguard.html

# If your project uses WebView with JS, uncomment the following
# and specify the fully qualified class name to the JavaScript interface
# class:
#-keepclassmembers class fqcn.of.javascript.interface.for.webview {
#   public *;
#}

# Uncomment this to preserve the line number information for
# debugging stack traces.
#-keepattributes SourceFile,LineNumberTable

# If you keep the line number information, uncomment this to
# hide the original source file name.
#-renamesourcefileattribute SourceFile

# ML Kit (the barcode scanner) finds its components by the class names in the manifest and builds
# each registrar with its no-argument constructor. firebase-components 16.x keeps the classes but not
# that constructor, which R8 then strips: the scanner's first detected code crashed the release app
# with a NullPointerException (`getClass()`). firebase-components 19 ships this rule itself.
-keep class * implements com.google.firebase.components.ComponentRegistrar {
    <init>();
}