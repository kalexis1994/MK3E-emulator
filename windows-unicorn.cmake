# Unicorn's optional alias unicorn.o requires symlink privileges on Windows.
# Keep the same contents under both names without changing system policy.
include_guard(GLOBAL)
function(add_custom_command)
    if("${ARGV}" MATCHES "unicorn_archive.*create_symlink")
        _add_custom_command(TARGET unicorn_archive POST_BUILD
            COMMAND "${CMAKE_COMMAND}" -E copy_if_different
                "$<TARGET_FILE:unicorn_archive>"
                "$<TARGET_FILE_DIR:unicorn_archive>/$<TARGET_PROPERTY:unicorn_archive,SYMLINK_NAME>")
    else()
        _add_custom_command(${ARGV})
    endif()
endfunction()
