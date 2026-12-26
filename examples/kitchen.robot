note A robot that cooks

learn double with amount
  answer amount times 2
done

learn cook with dish and minutes
  when minutes is less than 1 then
    say "The " plus dish plus " is burnt"
  or when minutes is less than 10 and also dish is not "soup" then
    say "The " plus dish plus " is ready in " plus minutes plus " minutes"
  otherwise
    say "The " plus dish plus " takes long: " plus minutes
  done
done

remember dishes as these "egg" and "soup" and "toast"
remember minutes as 4
for every dish in dishes
  please cook with dish and minutes
  remember minutes as double with minutes
done

do this 2 times
  say "Beep"
done
say "There were " plus size of dishes plus " dishes, first " plus item 0 of dishes
