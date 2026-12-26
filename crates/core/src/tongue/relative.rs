//! How a language says a distance in time: the words of `Intl.RelativeTimeFormat` with
//! `numeric: auto`, from CLDR 48.

/// The words of one unit of time. First are its names for two behind now, one behind, one ahead and
/// two ahead, empty where the language counts. Then come its count behind now and its count ahead,
/// each for one and for more: the plural forms that these languages have.
pub(super) struct Said(pub [&'static str; 4], pub [&'static str; 2], pub [&'static str; 2]);

/// The words of a language in both lengths, each from the year down to the minute.
pub(super) struct Relative {
    pub language: &'static str,
    pub now: &'static str,
    pub long: [Said; 6],
    pub short: [Said; 6],
}

/// English is first: a language without words of its own gets it.
pub(super) static RELATIVE: [Relative; 4] = [
    Relative {
        language: "en",
        now: "now",
        long: [
            Said(
                ["", "last year", "next year", ""],
                ["{0} year ago", "{0} years ago"],
                ["in {0} year", "in {0} years"],
            ),
            Said(
                ["", "last month", "next month", ""],
                ["{0} month ago", "{0} months ago"],
                ["in {0} month", "in {0} months"],
            ),
            Said(
                ["", "last week", "next week", ""],
                ["{0} week ago", "{0} weeks ago"],
                ["in {0} week", "in {0} weeks"],
            ),
            Said(
                ["", "yesterday", "tomorrow", ""],
                ["{0} day ago", "{0} days ago"],
                ["in {0} day", "in {0} days"],
            ),
            Said(
                ["", "", "", ""],
                ["{0} hour ago", "{0} hours ago"],
                ["in {0} hour", "in {0} hours"],
            ),
            Said(
                ["", "", "", ""],
                ["{0} minute ago", "{0} minutes ago"],
                ["in {0} minute", "in {0} minutes"],
            ),
        ],
        short: [
            Said(
                ["", "last yr.", "next yr.", ""],
                ["{0} yr. ago", "{0} yr. ago"],
                ["in {0} yr.", "in {0} yr."],
            ),
            Said(
                ["", "last mo.", "next mo.", ""],
                ["{0} mo. ago", "{0} mo. ago"],
                ["in {0} mo.", "in {0} mo."],
            ),
            Said(
                ["", "last wk.", "next wk.", ""],
                ["{0} wk. ago", "{0} wk. ago"],
                ["in {0} wk.", "in {0} wk."],
            ),
            Said(
                ["", "yesterday", "tomorrow", ""],
                ["{0} day ago", "{0} days ago"],
                ["in {0} day", "in {0} days"],
            ),
            Said(
                ["", "", "", ""],
                ["{0} hr. ago", "{0} hr. ago"],
                ["in {0} hr.", "in {0} hr."],
            ),
            Said(
                ["", "", "", ""],
                ["{0} min. ago", "{0} min. ago"],
                ["in {0} min.", "in {0} min."],
            ),
        ],
    },
    Relative {
        language: "nb",
        now: "nå",
        long: [
            Said(
                ["", "i fjor", "neste år", ""],
                ["for {0} år siden", "for {0} år siden"],
                ["om {0} år", "om {0} år"],
            ),
            Said(
                ["", "forrige måned", "neste måned", ""],
                ["for {0} måned siden", "for {0} måneder siden"],
                ["om {0} måned", "om {0} måneder"],
            ),
            Said(
                ["", "forrige uke", "neste uke", ""],
                ["for {0} uke siden", "for {0} uker siden"],
                ["om {0} uke", "om {0} uker"],
            ),
            Said(
                ["i forgårs", "i går", "i morgen", "i overmorgen"],
                ["for {0} dag siden", "for {0} dager siden"],
                ["om {0} dag", "om {0} dager"],
            ),
            Said(
                ["", "", "", ""],
                ["for {0} time siden", "for {0} timer siden"],
                ["om {0} time", "om {0} timer"],
            ),
            Said(
                ["", "", "", ""],
                ["for {0} minutt siden", "for {0} minutter siden"],
                ["om {0} minutt", "om {0} minutter"],
            ),
        ],
        short: [
            Said(
                ["", "i fjor", "neste år", ""],
                ["for {0} år siden", "for {0} år siden"],
                ["om {0} år", "om {0} år"],
            ),
            Said(
                ["", "forrige md.", "neste md.", ""],
                ["for {0} md. siden", "for {0} md. siden"],
                ["om {0} md.", "om {0} md."],
            ),
            Said(
                ["", "forrige uke", "neste uke", ""],
                ["for {0} u. siden", "for {0} u. siden"],
                ["om {0} u.", "om {0} u."],
            ),
            Said(
                ["i forgårs", "i går", "i morgen", "i overmorgen"],
                ["for {0} d. siden", "for {0} d. siden"],
                ["om {0} d.", "om {0} d."],
            ),
            Said(
                ["", "", "", ""],
                ["for {0} t siden", "for {0} t siden"],
                ["om {0} t", "om {0} t"],
            ),
            Said(
                ["", "", "", ""],
                ["for {0} min siden", "for {0} min siden"],
                ["om {0} min", "om {0} min"],
            ),
        ],
    },
    Relative {
        language: "nn",
        now: "no",
        long: [
            Said(
                ["", "i fjor", "neste år", ""],
                ["for {0} år sidan", "for {0} år sidan"],
                ["om {0} år", "om {0} år"],
            ),
            Said(
                ["", "førre månad", "neste månad", ""],
                ["for {0} månad sidan", "for {0} månadar sidan"],
                ["om {0} månad", "om {0} månadar"],
            ),
            Said(
                ["", "førre veke", "neste veke", ""],
                ["for {0} veke sidan", "for {0} veker sidan"],
                ["om {0} veke", "om {0} veker"],
            ),
            Said(
                ["i førgår", "i går", "i morgon", "i overmorgon"],
                ["for {0} dag siden", "for {0} døgn sidan"],
                ["om {0} dag", "om {0} dager"],
            ),
            Said(
                ["", "", "", ""],
                ["for {0} time sidan", "for {0} timar sidan"],
                ["om {0} time", "om {0} timar"],
            ),
            Said(
                ["", "", "", ""],
                ["for {0} minutt sidan", "for {0} minutt sidan"],
                ["om {0} minutt", "om {0} minutt"],
            ),
        ],
        short: [
            Said(
                ["", "i fjor", "neste år", ""],
                ["for {0} år sidan", "for {0} år sidan"],
                ["om {0} år", "om {0} år"],
            ),
            Said(
                ["", "førre md.", "neste md.", ""],
                ["for {0} md. sidan", "for {0} md. sidan"],
                ["om {0} md.", "om {0} md."],
            ),
            Said(
                ["", "førre veke", "neste veke", ""],
                ["for {0} v. sidan", "for {0} v. sidan"],
                ["om {0} v.", "om {0} v."],
            ),
            Said(
                ["i forgårs", "i går", "i morgon", "i overmorgen"],
                ["for {0} d. sidan", "for {0} d. sidan"],
                ["om {0} d.", "om {0} d."],
            ),
            Said(
                ["", "", "", ""],
                ["for {0} t sidan", "for {0} t sidan"],
                ["om {0} t", "om {0} t"],
            ),
            Said(
                ["", "", "", ""],
                ["for {0} min sidan", "for {0} min sidan"],
                ["om {0} min", "om {0} min"],
            ),
        ],
    },
    Relative {
        language: "fil",
        now: "ngayon",
        long: [
            Said(
                ["", "nakaraang taon", "susunod na taon", ""],
                ["{0} taon ang nakalipas", "{0} taon ang nakalipas"],
                ["sa {0} taon", "sa {0} taon"],
            ),
            Said(
                ["", "nakaraang buwan", "susunod na buwan", ""],
                ["{0} buwan ang nakalipas", "{0} buwan ang nakalipas"],
                ["sa {0} buwan", "sa {0} buwan"],
            ),
            Said(
                ["", "nakalipas na linggo", "susunod na linggo", ""],
                ["{0} linggo ang nakalipas", "{0} linggo ang nakalipas"],
                ["sa {0} linggo", "sa {0} linggo"],
            ),
            Said(
                ["Araw bago ang kahapon", "kahapon", "bukas", "Samakalawa"],
                ["{0} araw ang nakalipas", "{0} araw ang nakalipas"],
                ["sa {0} araw", "sa {0} araw"],
            ),
            Said(
                ["", "", "", ""],
                ["{0} oras ang nakalipas", "{0} oras ang nakalipas"],
                ["sa {0} oras", "sa {0} oras"],
            ),
            Said(
                ["", "", "", ""],
                ["{0} minuto ang nakalipas", "{0} minuto ang nakalipas"],
                ["sa {0} minuto", "sa {0} minuto"],
            ),
        ],
        short: [
            Said(
                ["", "nakaraang taon", "susunod na taon", ""],
                ["{0} taon ang nakalipas", "{0} taon ang nakalipas"],
                ["sa {0} taon", "sa {0} taon"],
            ),
            Said(
                ["", "nakaraang buwan", "susunod na buwan", ""],
                ["{0} buwan ang nakalipas", "{0} buwan ang nakalipas"],
                ["sa {0} buwan", "sa {0} buwan"],
            ),
            Said(
                ["", "nakaraang linggo", "susunod na linggo", ""],
                ["{0} linggo ang nakalipas", "{0} (na) linggo ang nakalipas"],
                ["sa {0} linggo", "sa {0} linggo"],
            ),
            Said(
                ["Araw bago ang kahapon", "kahapon", "bukas", "Samakalawa"],
                ["{0} araw ang nakalipas", "{0} (na) araw ang nakalipas"],
                ["sa {0} (na) araw", "sa {0} araw"],
            ),
            Said(
                ["", "", "", ""],
                ["{0} oras ang nakalipas", "{0} oras ang nakalipas"],
                ["sa {0} oras", "sa {0} (na) oras"],
            ),
            Said(
                ["", "", "", ""],
                ["{0} min. ang nakalipas", "{0} min. ang nakalipas"],
                ["sa {0} min.", "sa {0} min."],
            ),
        ],
    },
];
