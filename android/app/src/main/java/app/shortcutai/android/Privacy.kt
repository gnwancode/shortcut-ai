package app.shortcutai.android

/** Conservative local redaction before text leaves the device. */
object Privacy {
    private val email = Regex("(?i)\\b[A-Z0-9._%+-]+@[A-Z0-9.-]+\\.[A-Z]{2,}\\b")
    private val keys = Regex(
        "(?i)\\b(?:sk-[a-z0-9_-]{16,}|ghp_[a-z0-9]{20,}|xox[baprs]-[a-z0-9-]{10,}|" +
            "AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{20,})\\b"
    )
    private val card = Regex("\\b(?:\\d[ -]?){13,19}\\b")

    fun redact(value: String): String = value
        .replace(keys, "[SECRET]")
        .replace(email, "[EMAIL]")
        .replace(card) { match ->
            val digits = match.value.count(Char::isDigit)
            if (digits in 13..19 && luhn(match.value.filter(Char::isDigit))) "[CARD]" else match.value
        }

    private fun luhn(digits: String): Boolean {
        var sum = 0
        var double = false
        for (index in digits.indices.reversed()) {
            var value = digits[index] - '0'
            if (double) {
                value *= 2
                if (value > 9) value -= 9
            }
            sum += value
            double = !double
        }
        return sum % 10 == 0
    }
}
