package notifications

import (
	"cmp"
	"context"
	"slices"
	"strconv"
	"strings"
	"unicode"
	"unicode/utf8"
)

// translate looks up key with the application's Translate function, then replaces its :name,
// :Name and :NAME placeholders, as Laravel's translator does.
func (c *center) translate(ctx context.Context, key string, replace map[string]any) string {
	if c.config.Translate != nil {
		key = c.config.Translate(ctx, key)
	}

	return replacePlaceholders(key, replace)
}

// replacePlaceholders replaces the :name, :Name and :NAME placeholders in text. Strings and numbers
// are substituted as they are, true as 1, and false and nil as an empty string. Longer names win,
// so :names isn't read as :name followed by an s.
func replacePlaceholders(text string, replace map[string]any) string {
	if len(replace) == 0 || !strings.Contains(text, ":") {
		return text
	}

	type token struct{ name, value string }
	tokens := make([]token, 0, 3*len(replace))
	for name, value := range replace {
		text, ok := placeholderValue(value)
		if !ok {
			continue
		}
		tokens = append(tokens,
			token{":" + name, text},
			token{":" + upperFirst(name), upperFirst(text)},
			token{":" + strings.ToUpper(name), strings.ToUpper(text)},
		)
	}
	slices.SortFunc(tokens, func(a, b token) int {
		return cmp.Or(cmp.Compare(len(b.name), len(a.name)), cmp.Compare(a.name, b.name))
	})

	var out strings.Builder
	for {
		at := strings.IndexByte(text, ':')
		if at < 0 {
			out.WriteString(text)

			return out.String()
		}
		out.WriteString(text[:at])
		text = text[at:]
		i := slices.IndexFunc(tokens, func(t token) bool { return strings.HasPrefix(text, t.name) })
		if i < 0 {
			out.WriteByte(':')
			text = text[1:]

			continue
		}
		out.WriteString(tokens[i].value)
		text = text[len(tokens[i].name):]
	}
}

func placeholderValue(value any) (string, bool) {
	switch value := value.(type) {
	case nil:
		return "", true
	case string:
		return value, true
	case bool:
		if value {
			return "1", true
		}

		return "", true
	case int:
		return strconv.Itoa(value), true
	case int64:
		return strconv.FormatInt(value, 10), true
	case int32:
		return strconv.FormatInt(int64(value), 10), true
	case uint:
		return strconv.FormatUint(uint64(value), 10), true
	case uint64:
		return strconv.FormatUint(value, 10), true
	case float64:
		return strconv.FormatFloat(value, 'f', -1, 64), true
	case float32:
		return strconv.FormatFloat(float64(value), 'f', -1, 32), true
	default:
		return "", false
	}
}

func upperFirst(s string) string {
	r, size := utf8.DecodeRuneInString(s)
	if size == 0 {
		return s
	}

	return string(unicode.ToUpper(r)) + s[size:]
}
