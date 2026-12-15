---
id: "01a27bfc-786c-77bb-be2d-5133f47d0c44"
key: "DEC-39"
rejected: ["More decimals until some significant figures show, as an amount is printed (DEC-26): a p value this small comes from an approximation of a tail and is not known to those figures, and its text would have no bound on its length", "Scientific notation (`3.0e-8`): the same figures that are not known, in a form no other number of the output has", "More decimals for every probability: the ordinary ones would change, and the smallest would still round to 0", "The number for a probability of exactly 0 or 1, and the bound only for one that is neither: the p value of a statistic far from 0 is worked out as exactly 0 and the complement of a small tail as exactly 1, so the line the issue is about would still read `0.0000`", "A floor under each tail in the methods, so that none is worked out as 0: each method would need one, a complement within the last digit of 1 cannot be kept from being 1, and the JSON would hold a number no formula gave", "The rule in the views alone: the words of the conclusion of `decision` are made in the domain and name a probability, and would go on printing it by another rule"]
serves: ["REQ-37"]
title: "A probability its four decimals would print as 0 or 1 is printed as the bound `< 0.0001` or `> 0.9999`"
---
`domain::analysis::probability_text` is the one place a probability is written as text. It prints the number with the decimals of `Unit::Probability`, unless that text is the text of 0 or the text of 1. Then it prints the bound the decimals give: `< 0.0001`, the smallest number they show, or `> 0.9999`, the largest below 1.

A probability worked out as exactly 0 or exactly 1 is printed as the bound too. The bound is true of it, and the methods cannot tell such a number from a tail too small to hold: the two-sided p value of a normal statistic is exactly 0 from 40 standard errors on, where `normal_cdf` stops (and from a little below that, where the tail is under the smallest number), a sign test over many pairs on one side sums to 0, the probability of a posterior above its baseline is exactly 1 when the tail below is under the last digit, and a share of draws is 0 or 1 when none or all fall on one side. A p value that is 1 because nothing differs (a sign test of an even split, a coefficient of 0) reads `> 0.9999`; that is true of it, and the JSON holds the 1. A threshold of `decision` set at 0.99995 or above reads `> 0.9999` as a figure for the same reason.

`infra::view::finding::scalar_text` calls the function for the unit, so a figure and each end of an interval of every finding are printed by it; no method is named in the views. `decision` calls it for the probability in the words of its conclusion, which had three decimals: the words and the figure of that probability now read alike.

What the decimals show is printed as before, the rounding included: 0.00005 is `0.0001`, and 0.99995 and above is the bound.

Two probabilities below the decimals print alike. The JSON holds each number as it was worked out (it did before), and that is where they are told apart; a number worked out as 0 or 1 is 0 or 1 there.

A proportion, a number and the other units are printed as they were: a proportion is a share that was counted, and DEC-26 and the rule of a ratio near 1 stand.
