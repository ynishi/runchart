---
id: "01a26cfe-7c80-73ff-9d32-6579bc507727"
key: "DEC-9"
rejected: ["A statistics crate or a random-number crate in the domain: the domain depends on nothing, and the functions needed are few", "A generator passed in by the caller: a seed as a parameter of the method gives the same guarantee with one thing less to pass", "A conclusion for groups split after the fact: such groups say nothing about cause", "Too few and no value as conclusion codes: they are states of the evidence, which every method reports the same way", "The odds ratio per raw unit alone: a variable of a tiny spread overflows it"]
serves: ["REQ-9"]
title: "A Beta posterior, a seeded generator, posterior draws and the bootstrap, a utility with a threshold, and a logistic regression, all written in the domain"
---
`analysis::special` holds the logarithm of the gamma function, the regularised incomplete beta function and its inverse by bisection, and the normal distribution and its inverse. `analysis::random::Generator` is xoshiro256** seeded through SplitMix64, with draws of a uniform, a normal (Box-Muller), a gamma (Marsaglia-Tsang) and a Beta; a method that draws takes `seed` (0 unless given) and `draws` (10,000 unless given, from 100 to 1,000,000) and prints both.

`bayes`: the posterior of `good/total` from Beta(a, b) is Beta(a + good, b + total - good); the uniform prior is always given, and a declared prior `{ mean, strength }` is Beta(mean x strength, (1 - mean) x strength). No conclusion is ever set.

`posterior-difference`: each draw takes each group's rate from Beta(1 + good, 1 + total - good) and gives the other minus the reference in points. `bootstrap-change` (parameter `value_metric`): each draw resamples each group's units with replacement and gives the change of the mean in percent; a group with no unit carrying the value gives a missing figure with the reason, not 0.

`utility` (parameters `value_metric`, `lambda` 0.1, `lambdas`, `threshold` 0.8, `needed` 20, `beside`): U is the difference in points minus lambda times the change in percent, draw by draw. Too few when either group has fewer than `needed` (the fewer of the units judged and the units carrying the value), with the figures still given; otherwise `adopt` at or above the threshold, `do_not_adopt` at or below 1 minus it, `no_clear_difference` between. Groups split after the fact get the figures and no conclusion.

`logit` (parameters `variables`, `max` 3, `per_variable` 10): Newton steps with step halving on standardised columns and a Cholesky solve. A variable is a named value, a condition mapped to numbers, or an indicator. Units missing a variable are left out and counted; a variable with one value is left out and named. The smaller side of the results must be at least `per_variable` for each variable fitted before a conclusion. One kind of result, no usable variable, collinear variables, and a fit that does not converge (a sign of complete separation) give the reason and no figures. Each variable has the odds ratio per unit with its Wald interval and p value, and the odds ratio per standard deviation; a figure per unit too large to print is given as missing.
