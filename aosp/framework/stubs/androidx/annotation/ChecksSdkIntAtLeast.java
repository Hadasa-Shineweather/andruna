// Compile-only stub: androidx.annotation (prebuilts/sdk) is not fetched. It declares the annotation as the
// framework's sources use it (modules-utils' SdkLevel); it is not packaged.
package androidx.annotation;

import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;

@Retention(RetentionPolicy.CLASS)
@Target({ElementType.METHOD, ElementType.FIELD})
public @interface ChecksSdkIntAtLeast {
    int api() default -1;

    String codename() default "";

    int parameter() default -1;

    int lambda() default -1;
}
