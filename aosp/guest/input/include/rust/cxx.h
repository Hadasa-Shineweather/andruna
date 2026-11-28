/*
 * The part of the cxx bridge's C++ types that libinput's headers name, for
 * Andruna's libinput build without its Rust libraries (aosp/guest/input).
 *
 * InputVerifier.h keeps its Rust verifier in a rust::Box. Here rust::Box
 * is a move-only owning pointer whose deleter, rust::box_drop<T>, is
 * defined next to T (input_verifier.cpp for the verifier).
 */

#pragma once

namespace rust {

template <typename T>
void box_drop(T* p);

template <typename T>
class Box {
public:
    explicit Box(T* p) : p_(p) {}
    Box(Box&& other) noexcept : p_(other.p_) { other.p_ = nullptr; }
    Box& operator=(Box&& other) noexcept {
        if (this != &other) {
            reset();
            p_ = other.p_;
            other.p_ = nullptr;
        }
        return *this;
    }
    Box(const Box&) = delete;
    Box& operator=(const Box&) = delete;
    ~Box() { reset(); }

    T& operator*() const { return *p_; }
    T* operator->() const { return p_; }

private:
    void reset() {
        if (p_ != nullptr) box_drop(p_);
        p_ = nullptr;
    }
    T* p_;
};

} // namespace rust
