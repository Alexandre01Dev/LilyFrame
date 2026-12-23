// lilyframe_json.hpp: what a page and a C++ program give each other, as C++ values. Included by lilyframe.hpp.
//
// bool, numbers, texts, std::optional, std::vector, std::map<std::string, T> and json::Value cross as they are. A struct, or an
// enum, crosses by two functions beside it, in its own namespace:
//
//     struct Item { std::string name; int count = 0; };
//     void to_json(std::string &to, const Item &item) {
//         lilyframe::json::fields(to, "name", item.name, "count", item.count);
//     }
//     void from_json(const lilyframe::json::Value &from, Item &item) {
//         lilyframe::json::fields(from, "name", item.name, "count", item.count);
//     }
#ifndef LILYFRAME_JSON_HPP
#define LILYFRAME_JSON_HPP

#include "lilyframe_embed.h"

#include <charconv>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <limits>
#include <locale>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <type_traits>
#include <utility>
#include <variant>
#include <vector>

namespace lilyframe {

/// A call the library refused, or that failed: an LFE_* status, and the library's sentence.
class Error : public std::runtime_error {
public:
    Error(std::uint32_t status, const std::string &sentence) : std::runtime_error(sentence), status_(status) {}
    std::uint32_t status() const noexcept { return status_; }

private:
    std::uint32_t status_;
};

namespace json {

/// A JSON value, to read. What is asked for as something else than it is throws an Error.
class Value {
public:
    using List = std::vector<Value>;
    using Object = std::vector<std::pair<std::string, Value>>;

    static Value parse(std::string_view text);

    bool is_null() const noexcept { return is_.index() == 0; }
    bool as_bool() const { return held<bool>(1); }
    /// Exact over all of its 64 bits.
    std::int64_t as_int() const { return held<std::int64_t>(2); }
    double as_float() const { return is_.index() == 2 ? static_cast<double>(as_int()) : held<double>(3); }
    const std::string &as_text() const { return held<std::string>(4); }
    const List &items() const { return held<List>(5); }
    const Object &members() const { return held<Object>(6); }
    /// A member of an object; null when it is not there.
    const Value &operator[](std::string_view name) const {
        static const Value none{};
        for (const auto &member : members()) {
            if (member.first == name) return member.second;
        }
        return none;
    }
    /// As a type of the program's: value.as<std::vector<Item>>().
    template <class T> T as() const;

private:
    class Reader;
    friend void write_value(std::string &to, const Value &value);

    template <class T> const T &held(std::size_t kind) const {
        static const char *const names[] = {"null",   "true or false", "a whole number", "a number",
                                            "a text", "a list",        "an object"};
        if (const T *here = std::get_if<T>(&is_)) return *here;
        throw Error(LFE_INVALID_ARGUMENT, std::string(names[kind]) + " was expected, not " + names[is_.index()]);
    }

    std::variant<std::nullptr_t, bool, std::int64_t, double, std::string, List, Object> is_;
};

/// A text as JSON, between its quotes.
inline std::string quote(std::string_view text) {
    std::string to = "\"";
    for (const char c : text) {
        if (c == '"' || c == '\\') {
            (to += '\\') += c;
        } else if (static_cast<unsigned char>(c) < 0x20) {
            char code[8];
            std::snprintf(code, sizeof code, "\\u%04x", static_cast<unsigned>(c));
            to += code;
        } else {
            to += c;
        }
    }
    return to += '"';
}

namespace detail {

template <class T> struct is_optional : std::false_type {};
template <class T> struct is_optional<std::optional<T>> : std::true_type {};
template <class T, class = void> struct is_list : std::false_type {};
template <class T>
struct is_list<T, std::void_t<typename T::value_type, decltype(std::declval<const T &>().begin())>> : std::true_type {};
template <class T, class = void> struct is_map : std::false_type {};
template <class T> struct is_map<T, std::void_t<typename T::mapped_type>> : std::true_type {};

}  // namespace detail

/// Adds a value of the program's to `to`, as JSON.
template <class T> void write(std::string &to, const T &value) {
    if constexpr (std::is_same_v<T, std::nullptr_t> || std::is_same_v<T, std::nullopt_t>) {
        to += "null";
    } else if constexpr (std::is_same_v<T, bool>) {
        to += value ? "true" : "false";
    } else if constexpr (std::is_integral_v<T>) {
        to += std::to_string(value);
    } else if constexpr (std::is_floating_point_v<T>) {
        if (!std::isfinite(value)) throw Error(LFE_INVALID_ARGUMENT, "a number that is not finite has no JSON");
        // (Not by printf: a program may have its user's locale, which may write a comma.)
        std::ostringstream digits;
        digits.imbue(std::locale::classic());
        digits.precision(std::numeric_limits<T>::max_digits10);
        digits << value;
        to += digits.str();
    } else if constexpr (std::is_convertible_v<const T &, std::string_view>) {
        to += quote(value);
    } else if constexpr (std::is_same_v<T, Value>) {
        write_value(to, value);
    } else if constexpr (detail::is_optional<T>::value) {
        if (value) write(to, *value);
        else to += "null";
    } else if constexpr (detail::is_map<T>::value) {
        char before = '{';
        for (const auto &[name, item] : value) {
            (to += std::exchange(before, ',')) += quote(name);
            write(to += ':', item);
        }
        to += before == '{' ? "{}" : "}";
    } else if constexpr (detail::is_list<T>::value) {
        char before = '[';
        for (const auto &item : value) write<typename T::value_type>(to += std::exchange(before, ','), item);
        to += before == '[' ? "[]" : "]";
    } else {
        to_json(to, value);  // the type's own, found beside it
    }
}

template <class T> std::string stringify(const T &value) {
    std::string to;
    write(to, value);
    return to;
}

/// A JSON array of values of several types: a call's arguments.
template <class... A> std::string list(const A &...values) {
    std::string to = "[";
    [[maybe_unused]] const char *before = "";
    ((write(to += before, values), before = ","), ...);
    return to += ']';
}

inline void write_value(std::string &to, const Value &value) {
    std::visit(
        [&](const auto &held) {
            if constexpr (std::is_same_v<std::decay_t<decltype(held)>, Value::Object>) {
                char before = '{';
                for (const auto &[name, item] : held) {
                    write_value(((to += std::exchange(before, ',')) += quote(name)) += ':', item);
                }
                to += before == '{' ? "{}" : "}";
            } else {
                write(to, held);
            }
        },
        value.is_);
}

/// Reads a value into one of the program's.
template <class T> void read(const Value &from, T &to) {
    if constexpr (std::is_same_v<T, Value>) {
        to = from;
    } else if constexpr (std::is_same_v<T, bool>) {
        to = from.as_bool();
    } else if constexpr (std::is_integral_v<T>) {
        const std::int64_t whole = from.as_int();
        to = static_cast<T>(whole);
        if (static_cast<std::int64_t>(to) != whole || (whole < 0 && std::is_unsigned_v<T>)) {
            throw Error(LFE_INVALID_ARGUMENT, std::to_string(whole) + " is out of the bounds of its type");
        }
    } else if constexpr (std::is_floating_point_v<T>) {
        to = static_cast<T>(from.as_float());
    } else if constexpr (std::is_same_v<T, std::string> || std::is_same_v<T, std::string_view>) {
        to = from.as_text();
    } else if constexpr (detail::is_optional<T>::value) {
        if (from.is_null()) to.reset();
        else read(from, to.emplace());
    } else if constexpr (detail::is_map<T>::value) {
        to.clear();
        for (const auto &[name, item] : from.members()) read(item, to[name]);
    } else if constexpr (detail::is_list<T>::value) {
        to.clear();
        for (const Value &item : from.items()) to.push_back(item.as<typename T::value_type>());
    } else {
        from_json(from, to);  // the type's own, found beside it
    }
}

template <class T> T Value::as() const {
    static_assert(!std::is_same_v<T, std::string_view>, "the text goes with its Value: take a std::string");
    T to{};
    read(*this, to);
    return to;
}

namespace detail {

template <class T, class... Rest>
void write_fields(std::string &to, std::string_view name, const T &value, const Rest &...rest) {
    write((to += quote(name)) += ':', value);
    if constexpr (sizeof...(rest) != 0) write_fields(to += ',', rest...);
}

}  // namespace detail

/// The members of a struct, for its to_json: names and values in turn.
template <class... Fields> void fields(std::string &to, const Fields &...names_and_values) {
    detail::write_fields(to += '{', names_and_values...);
    to += '}';
}

/// The members of a struct, for its from_json. One that is not there is an error, or a std::optional without a value.
template <class T, class... Rest> void fields(const Value &from, std::string_view name, T &value, Rest &&...rest) {
    try {
        read(from[name], value);
    } catch (const Error &error) {
        throw Error(error.status(), std::string(name) + ": " + error.what());
    }
    if constexpr (sizeof...(rest) != 0) fields(from, rest...);
}

/// The text may come from a page: nothing is taken for granted of it.
class Value::Reader {
public:
    explicit Reader(std::string_view text) : at_(text.data()), end_(text.data() + text.size()) {}

    Value whole() {
        Value value = next(0);
        if (peek() != 0 || at_ != end_) wrong();
        return value;
    }

private:
    [[noreturn]] static void wrong() { throw Error(LFE_INVALID_ARGUMENT, "this is not JSON"); }

    char peek() {
        while (at_ != end_ && (*at_ == ' ' || *at_ == '\t' || *at_ == '\n' || *at_ == '\r')) ++at_;
        return at_ == end_ ? '\0' : *at_;
    }
    bool take(char c) {
        if (peek() != c || at_ == end_) return false;
        ++at_;
        return true;
    }
    void want(std::string_view word) {
        if (static_cast<std::size_t>(end_ - at_) < word.size() || std::string_view(at_, word.size()) != word) wrong();
        at_ += word.size();
    }

    Value next(int depth) {
        if (depth > 128) throw Error(LFE_INVALID_ARGUMENT, "this JSON is nested past 128 levels");
        Value value;
        if (take('{')) {
            Object &members = value.is_.emplace<Object>();
            while (!take('}')) {
                if (!members.empty() && !take(',')) wrong();
                peek();
                std::string name = text();
                if (!take(':')) wrong();
                members.emplace_back(std::move(name), next(depth + 1));
            }
        } else if (take('[')) {
            List &items = value.is_.emplace<List>();
            while (!take(']')) {
                if (!items.empty() && !take(',')) wrong();
                items.push_back(next(depth + 1));
            }
        } else {
            switch (peek()) {
                case '"': value.is_ = text(); break;
                case 't': want("true"); value.is_ = true; break;
                case 'f': want("false"); value.is_ = false; break;
                case 'n': want("null"); break;
                default: number(value);
            }
        }
        return value;
    }

    void number(Value &value) {
        const char *from = at_;
        while (at_ != end_ && std::string_view("+-.eE0123456789").find(*at_) != std::string_view::npos) ++at_;
        std::int64_t whole = 0;
        if (const auto read = std::from_chars(from, at_, whole); read.ec == std::errc() && read.ptr == at_) {
            value.is_ = whole;
            return;
        }
        std::istringstream digits(std::string(from, at_));
        digits.imbue(std::locale::classic());
        double number = 0;
        if (!(digits >> number) || digits.peek() != std::istringstream::traits_type::eof()) wrong();
        value.is_ = number;
    }

    std::string text() {
        want("\"");
        std::string to;
        for (;;) {
            if (at_ == end_) wrong();
            char c = *at_++;
            if (c == '"') return to;
            if (c != '\\') {
                to += c;
                continue;
            }
            if (at_ == end_) wrong();
            switch (c = *at_++) {
                case 'b': to += '\b'; break;
                case 'f': to += '\f'; break;
                case 'n': to += '\n'; break;
                case 'r': to += '\r'; break;
                case 't': to += '\t'; break;
                case 'u': character(to); break;
                default: to += c;
            }
        }
    }

    std::uint32_t unit() {
        std::uint32_t code = 0;
        if (end_ - at_ < 4) wrong();
        if (const auto read = std::from_chars(at_, at_ + 4, code, 16); read.ec != std::errc() || read.ptr != at_ + 4) wrong();
        at_ += 4;
        return code;
    }

    /// \uXXXX, or two of them for a character past the first 65536. Half a pair is no character: U+FFFD.
    void character(std::string &to) {
        std::uint32_t code = unit();
        if (code >= 0xD800 && code < 0xDC00 && end_ - at_ >= 2 && at_[0] == '\\' && at_[1] == 'u') {
            at_ += 2;
            const std::uint32_t low = unit();
            code = low >= 0xDC00 && low < 0xE000 ? 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00) : 0xFFFD;
        }
        if (code >= 0xD800 && code < 0xE000) code = 0xFFFD;
        const auto add = [&](std::uint32_t byte) { to += static_cast<char>(byte); };
        if (code < 0x80) return add(code);
        if (code < 0x800) {
            add(0xC0 | code >> 6);
        } else {
            if (code < 0x10000) {
                add(0xE0 | code >> 12);
            } else {
                add(0xF0 | code >> 18);
                add(0x80 | (code >> 12 & 0x3F));
            }
            add(0x80 | (code >> 6 & 0x3F));
        }
        add(0x80 | (code & 0x3F));
    }

    const char *at_, *end_;
};

inline Value Value::parse(std::string_view text) { return Reader(text).whole(); }

}  // namespace json
}  // namespace lilyframe

#endif
