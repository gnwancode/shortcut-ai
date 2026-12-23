# OkHttp / ML Kit / kotlinx-coroutines ship consumer rules. Keep attributes
# used by reflection-based serializers and AndroidX resource shrinking.
-keepattributes Signature, InnerClasses, EnclosingMethod, *Annotation*

# org.json is part of the Android framework; these rules only suppress
# warnings from libraries referencing optional annotations.
-dontwarn org.jetbrains.annotations.**
