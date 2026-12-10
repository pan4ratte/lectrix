// Lectrix: Acrobat's form functions where MuPDF's (source/pdf/js/util.js) differ, so that
// the formats and calculations Prepare form writes work in Lectrix as in Acrobat (ADR
// 0041). Run once a document's scripts are on, after its own document-level scripts; Rust
// calls this function with the names of those its scripts define themselves, which are
// left alone.
(function (keep) {
	// A number as Acrobat's util.printf("%,<sepStyle>.<nDec>f") writes it, separator
	// style 4 (1'234.56) included, which MuPDF's printf lacks.
	function printNumber(value, nDec, sepStyle) {
		var seps = [[',', '.'], ['', '.'], ['.', ','], ['', ','], ["'", '.']];
		var sep = seps[sepStyle] || seps[0];
		var text = Math.abs(value).toFixed(nDec);
		var point = text.indexOf('.');
		var whole = point < 0 ? text : text.substring(0, point);
		var out = '';
		for (var i = 0; i < whole.length; i++) {
			if (i > 0 && (whole.length - i) % 3 === 0)
				out += sep[0];
			out += whole.charAt(i);
		}
		if (point >= 0)
			out += sep[1] + text.substring(point + 1);
		return (value < 0 && Number(text) !== 0 ? '-' : '') + out;
	}

	// As Acrobat's: the text colour changes only for the red styles (MuPDF's sets it
	// black for every positive number).
	if (!keep.AFNumber_Format) AFNumber_Format = function (nDec, sepStyle, negStyle, currStyle, strCurrency, bCurrencyPrepend) {
		var value = AFMakeNumber(event.value);
		if (value == null) {
			event.value = '';
			return;
		}
		var negative = value < 0;
		if (negStyle == 1 || negStyle == 3)
			event.target.textColor = negative ? color.red : color.black;
		var text = printNumber(value, nDec, sepStyle);
		if ((negStyle != 0 || bCurrencyPrepend) && text.charAt(0) == '-')
			text = text.substring(1);
		var out = negative && bCurrencyPrepend && negStyle == 0 ? '-' : '';
		var parens = negative && (negStyle == 2 || negStyle == 3);
		if (parens)
			out += '(';
		if (bCurrencyPrepend)
			out += strCurrency;
		out += text;
		if (!bCurrencyPrepend)
			out += strCurrency;
		if (parens)
			out += ')';
		event.value = out;
	};

	// As Acrobat's, with its third argument (the sign before the number).
	if (!keep.AFPercent_Format) AFPercent_Format = function (nDec, sepStyle, bPercentPrepend) {
		var value = AFMakeNumber(event.value);
		if (value == null) {
			event.value = '';
			return;
		}
		var text = printNumber(value * 100, nDec, sepStyle);
		event.value = bPercentPrepend ? '%' + text : text + '%';
	};

	// As Acrobat's: a number committed with a decimal comma is kept as a number, so that
	// calculations can read it.
	var numberKeystroke = AFNumber_Keystroke;
	if (!keep.AFNumber_Keystroke) AFNumber_Keystroke = function (nDec, sepStyle, negStyle, currStyle, strCurrency, bCurrencyPrepend) {
		numberKeystroke(nDec, sepStyle, negStyle, currStyle, strCurrency, bCurrencyPrepend);
		if (event.willCommit && event.rc && sepStyle > 1)
			event.value = String(event.value).replace(',', '.') * 1;
	};

	// As Acrobat's: values read as numbers (a decimal comma too), the sum, product and
	// average rounded to six decimals, as Acrobat does against binary noise. A field the
	// form doesn't have counts for nothing.
	if (!keep.AFSimple_Calculate) AFSimple_Calculate = function (cFunction, cFields) {
		var names = typeof cFields == 'string' ? cFields.split(/,[ ]?/) : cFields;
		var value = cFunction == 'PRD' ? 1 : 0;
		var count = 0;
		for (var i = 0; i < names.length; i++) {
			var f = this.getField(names[i]);
			if (!f)
				continue;
			var n = AFMakeNumber(f.value);
			if (n == null)
				n = 0;
			if (count == 0 && (cFunction == 'MIN' || cFunction == 'MAX'))
				value = n;
			switch (cFunction) {
			case 'AVG':
			case 'SUM': value += n; break;
			case 'PRD': value *= n; break;
			case 'MIN': value = Math.min(value, n); break;
			case 'MAX': value = Math.max(value, n); break;
			}
			count++;
		}
		if (cFunction == 'AVG' && count > 0)
			value /= count;
		if (cFunction == 'AVG' || cFunction == 'SUM' || cFunction == 'PRD')
			value = value.toFixed(6) * 1;
		event.value = value;
	};

	// A mask as Acrobat reads it when the value is committed: 9 a digit, A a letter, O a
	// letter or digit, X any character, anything else itself, put in where it wasn't typed
	// (MuPDF's knows no O, and its X is a letter or digit). Keys typed go to MuPDF's.
	var maskKeystroke = AFSpecial_KeystrokeEx;
	if (!keep.AFSpecial_KeystrokeEx) AFSpecial_KeystrokeEx = function (mask) {
		if (!event.willCommit) {
			maskKeystroke(mask);
			return;
		}
		var value = String(event.value);
		if (!value || !mask)
			return;
		var out = '';
		var v = 0;
		var ok = true;
		for (var m = 0; m < mask.length && ok; m++) {
			var c = mask.charAt(m);
			if (c != '9' && c != 'A' && c != 'O' && c != 'X') {
				out += c;
				if (value.charAt(v) == c)
					v++;
				continue;
			}
			if (v >= value.length) {
				ok = false;
				break;
			}
			var ch = value.charAt(v++);
			var digit = ch >= '0' && ch <= '9';
			var letter = (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z');
			if ((c == '9' && !digit) || (c == 'A' && !letter) || (c == 'O' && !digit && !letter))
				ok = false;
			out += ch;
		}
		if (!ok || v < value.length) {
			app.alert('The value entered (' + value + ') does not match the format of the field [ ' + event.target.name + ' ]: ' + mask);
			event.rc = false;
			return;
		}
		event.value = out;
	};
})
