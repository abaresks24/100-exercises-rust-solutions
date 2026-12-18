// TODO: this is an example of an orphan rule violation.
//  We're implementing a foreign trait (`PartialEq`, from `std`) on
//  a foreign type (`u32`, from `std`).
//  Look at the compiler error to get familiar with what it looks like.
//  Then delete the code below and move on to the next exercise.

// Solution: the code below was deleted. The compiler rejects it with
// error[E0117]: only traits defined in the current crate can be implemented
// for primitive types.
